# Test speed: runner, cache, scheduler, suites, stamps, core and sample

Why: `./dev test` grew from 1185 s to 3802 s in five passes, every check serial. The
replays dominate (check-ref-pictures alone 1500 s) and they are independent processes of
20-320 MB each on a 6-core/12-thread machine. This note is the interface of the pieces
that make them parallel and cached; `./dev check-test-infra` holds the negative controls.

## 1. The parallel runner: `tools/run_jobs.py`

Command line, for make recipes and shell scripts:

    python3 tools/run_jobs.py [--parallel N] [--mem-budget MB] [--timings FILE] --log-dir DIR JOBFILE

`JOBFILE`: one job per line, `NAME WEIGHT_MB COST -- SHELL COMMAND`. `NAME` is unique and
names the log `DIR/NAME.log` (stdout and stderr of the command). `WEIGHT_MB` is the job's
peak memory. `COST` orders the start (largest first, so the longest job does not start
last); it never changes the output. When a job ends and every job listed before it has
been reported, its log is copied to stdout: the output is the same byte for byte whatever
the parallelism or finishing order. A failed job adds `run_jobs: FAILED NAME exit=N log=PATH`;
the exit status is 1 if any job failed. Every job runs even after a failure, so one run
names every failing movie. `--timings` writes each job's exit, wall and CPU seconds and
peak RSS (from `wait4`).

From Python: `Slots(parallel, budget_mb)` admits work while both the count and the summed
weights fit (a job larger than the budget runs alone), highest priority first;
`with slots.hold(weight_mb, priority):` around a `subprocess.run`, or
`run_jobs(jobs, log_dir, slots)` with `Job(name, command, weight_mb, cost)`.

Parallelism: `--parallel`, else `RISTAR_JOBS`, else `min(8, cpus - 4)` (8 here); `SERIAL=1`
forces one job at a time (for debugging and for the equality control). Budget:
`--mem-budget`, else `RISTAR_MEM_BUDGET_MB`, else 6144.

Callers today: check-ref-pictures (through `Slots`), check-movies (`mk/movies.mk`, one job
per movie and configuration, `tests/movies/check_movie.sh`), check-game-sound
(`tests/game_sound/check.sh`, one job per movie plus the determinism rerun). The
decompiled build's `check-decomp` and the per-candidate gate are meant to call it the same
way: one job per movie, weight 64-128 MB, cost = frames.

## 1a. Using the runner from another check

For the verifier, the decompiled build (`check-decomp`), snapshots (`check-snapshots`) and any
check with more than one independent run. A check that brings its own pool is not counted
by the machine-wide budget.

### The contract for a job
A job is one independent piece of work: one function, one mutant, one movie, one window.
- It is a shell command. Its exit status 0 means it passed.
- Its stdout and stderr are its log. A job's lines should be complete on their own, for
  example `ok rejected <mutant>: ...`.
- It writes only under its own scratch directory, or under a path that contains its own
  name. Two jobs never write the same file. Shared inputs (build/gen, binaries, the ROM)
  are only read; build them before the jobs start, as a make prerequisite of the check.
- It has a weight: its peak memory in MB, every process it starts included. Measure it
  once with `RISTAR_MEM_REPORT=1 ./dev -- <one job's command>` or from `--timings`
  (max_rss), and round it up.
- It has a cost: any number that grows with its run time, such as frames or states. The
  largest start first, so the slowest job does not start last. Cost never changes the
  output.

### From make or shell: a job file
```
# NAME WEIGHT_MB COST -- COMMAND
fn_004D10        200 400  -- python3 tools/verify_leaf.py verify --fn 004D10 --label check
mutant-carry     200 400  -- python3 tools/verify_leaf.py check --only wrong-carry-flag
level1-held      128 3600 -- bash tests/decomp/one_movie.sh level1 held "$JOB_SCRATCH"
```
```
python3 tools/run_jobs.py --log-dir build/work/<check>/logs [--scratch build/work/<check>/jobs] \
        [--timings build/work/<check>/timings.txt] [--label <check>:] JOBFILE
```
- NAME is unique, has no `/`, and names the log `<log-dir>/NAME.log`.
- Every job sees `$JOB_NAME`. With `--scratch DIR` it also gets an empty `$JOB_SCRATCH`
  (= `DIR/NAME`), created fresh before it starts.
- Output: each job's whole log, in file order, printed as soon as that job and every job
  above it have finished. The output is identical byte for byte at any parallelism, and
  `SERIAL=1` runs one job at a time for debugging.
- A failed job adds `run_jobs: FAILED NAME exit=N log=PATH`. Every job still runs, so one
  run names every failure. The exit status is 1 if any job failed.
- Your check then prints its own summary line from the logs, or counts them as the
  runner prints them.

### From Python
```python
sys.path.insert(0, os.path.join(ROOT, "tools"))
from run_jobs import Job, Slots, run_jobs

failed = run_jobs([Job(name, command, weight_mb, cost), ...], log_dir,
                  scratch_dir=..., timings=..., label="check-x:")      # -> list of failed Job
# each Job afterwards has .returncode .seconds .cpu_seconds .max_rss_mb .log

slots = Slots()                       # for work that is not a shell command
with slots.hold(weight_mb, priority, label, cpu=1):   # cpu: processes it keeps busy
    subprocess.run(...)
```
To keep an existing loop's output, wrap it instead of rewriting it. Use a thread pool of
`slots.parallel` threads, each doing its unit of work inside `slots.hold(...)`, and print
the results in the original order (`pool.map` keeps order). `tests/verify/check_hand.py`
does this, and `tests/verify/check_verify_leaf_jobs.py` runs a checker's `--only` parts as
jobs and recomputes its summary line.

### Limits, the same everywhere
- Parallelism: `RISTAR_JOBS`, else `min(8, cpus-4)`, which is 8 on this machine.
  `SERIAL=1` means 1.
- Memory budget: `RISTAR_MEM_BUDGET_MB`, else 6144. A job starts only while the running
  jobs' weights plus its own fit the budget, or when nothing else runs.
- The machine-wide pool: when `RISTAR_SLOT_POOL` is set (`./dev` sets it to
  `<repo>/.git/ristar-slots`, shared by every checkout), each job also takes one of the
  machine's 10 CPU slots and its weight from the shared 6144 MB.
  - A check started by a suite already holds one slot (`RISTAR_POOL_INHERITED=1`) and can
    always run one of its own jobs in it, so nested runners never deadlock.
  - Inspect the pool with `./dev -- python3 tools/slot_pool.py show`.

### For the verifier worker specifically
- `check-verify-leaf` now goes through `tests/verify/check_verify_leaf_jobs.py`, which
  runs `tools/verify_leaf.py check --only <part>` once per part. It took 316 s serially
  and 82 s this way, with identical lines.
- The part list comes from `verify_leaf.py check --list`: one `KIND NAME` line per part,
  KIND one of `self accepted mutants seed open`, in the order check() runs them. A new
  self-check is a name in `CHECK_SELF_PARTS`. When `--list` fails, the wrapper falls back to
  the `accepted`, `mutants` and `open` case directories plus the `"<name>" in only` blocks
  of check(), which miss the seed fixtures and the controls run from a table.
- Each `check --only` process spends about 3.4 CPU-s starting up, roughly double the
  CPU of the serial run (638 against 323 CPU-s). If start-up can be made cheaper, say by
  loading less before the selected part, everything gets faster.
- Each part must keep writing only under `build/work/verify_leaf/<FN>/<label>/` or its
  own `check-<name>` directory. That is true today.
- In `mk/verify_leaf.mk`, change only the line
  `@python3 tools/verify_leaf.py check $(if $(ONLY),--only "$(ONLY)")` to
  `@python3 tests/verify/check_verify_leaf_jobs.py $(if $(ONLY),--only "$(ONLY)")`.
  The `gate-self-test` line before it stays as it is. Speed-2 makes this change on e97321a.

### For the snapshot worker (`check-snapshots`)
`tests/snapshots/check.py jobs` / `job NAME` already has the job contract. The whole
make recipe:
```
check-snapshots: build snapshots-omit $(BUILD)/oracle/refemu
	@mkdir -p $(BUILD)/check-snapshots
	@python3 tests/snapshots/check.py jobs $(SNAPSHOTS_ARGS) \
	  | awk '{ print $$1, 300, ($$1 ~ /^resume/ ? 1200 : 600), "-- python3 tests/snapshots/check.py job", $$1, "$(SNAPSHOTS_ARGS)" }' \
	  > $(BUILD)/check-snapshots/jobs.txt
	@python3 tools/run_jobs.py --log-dir $(BUILD)/check-snapshots/logs --label check-snapshots: \
	  $(BUILD)/check-snapshots/jobs.txt
	@python3 tests/snapshots/check.py summary
```
- Use the measured peak memory per job as WEIGHT_MB (300 here is a guess; take
  `max_rss` from `--timings`) and frames as COST.
- Drop `SNAPSHOTS_JOBS`: the pool decides; `SERIAL=1` replaces `SNAPSHOTS_JOBS=1`.
- Have a `summary` subcommand read `build/check-snapshots/<job>/result.json` and print the one
  `PASS: check-snapshots ...` line, so the suite sees one verdict.
- Its line in `tests/infra/checks.txt`: `check-snapshots 1 300 exact self`.
  `check-snapshots-all` goes in `soak`.

### For the side-build worker (`check-decomp`)
- One job per function or per movie, as a job file. Each job uses `$JOB_SCRATCH` for
  its per-invocation scratch paths, and the shared side build is a make prerequisite
  built before the jobs.
- A per-candidate probe run by hand outside a suite is wrapped the same way, so it
  waits for the pool instead of oversubscribing the machine. `./dev` does that
  automatically for any target listed in `tests/infra/checks.txt`.

## 2. The reference-capture cache: `tools/capture_cache.py`

A reference capture is a pure function of the reference binary, the ROM, the movie and the
command line. `make_key(kind, files, args)` is the SHA-256 of a text naming each file's
SHA-256 and every argument, so an entry can never be stale: a changed byte of any input is
a different key and a miss. check-ref-pictures keys on `build/oracle/refemu`, the ROM, the
movie and the whole command line (`--movie <movie> --frames N --frame-every 1`), and it
always runs the reference and builds the key for the whole movie length (`N = movie
frames`), whichever prefix or past-the-end pin a plan asks the game to replay. A planned
prefix is therefore served from the longer whole-movie entry (its needed frames are a
subset of the whole entry's differing frames) and gets the same result line as a fresh
prefix capture; control 32 of `./dev check-capture-cache-controls` checks that; control 33 checks `core_plan.py --range` floors and that a tail range missing its frames from a cached hashes entry captures in parallel and then hits.
Because every tool file the capture path imports is part of the key, editing one of them
(`tools/ref_pictures.py`, `tools/frame_pictures.py`, `tools/capture_cache.py`,
`tools/run_jobs.py`, `tools/slot_pool.py`) invalidates the reference entries and a warm
target must run again.

An entry (`build/cache/captures/<k[:2]>/<key>/`) holds `key.txt` (the text that was hashed),
`MANIFEST` (SHA-256 of each stored file's uncompressed bytes, ending in a checksum of the
MANIFEST itself) and `data/<name>.z` (zlib). Every read is verified; a MANIFEST that fails
its checksum, a missing file, a file that does not decompress or does not match its
SHA-256 raises `CacheCorrupt`, and the caller deletes the entry and runs the reference
again. A damaged entry is never used.

What is stored for check-ref-pictures: the reference's `hashes.txt` and, per movie, only the
frames on which some game run differed (the measure needs the reference's pixels only
there): 6820 frames, 111 MB for the 15 movies today. A later game that differs on a frame
the entry lacks runs the reference again and adds the frames; the result is the same as
with `REFRESH=1` (control (c)).

Writers and readers of one entry hold an `flock` on `<key>.lock`, files are written to a
temporary name and renamed, so concurrent runs, also from another checkout pointed at the
same root, cannot see a half-written entry (control (h)).

- `REFRESH=1` makes every lookup miss: every reference runs again and the stored entries
  are replaced. `--no-cache` runs without the cache at all.
- `./dev clean` keeps `build/cache/` (`CLEAN_CACHES` in mk/clean.mk): no entry can outlive
  its inputs, and the integrator's landing run after a clean would otherwise recapture
  everything. `./dev clean-cache` removes it.
- `python3 tools/capture_cache.py verify [ROOT]` reads and checks every entry;
  `prune DAYS [ROOT]` deletes entries not used for DAYS days (each use touches MANIFEST).
- The cache is per checkout (each worktree's own `build/`). The reference binary's bytes
  differ between checkouts (debug paths), so a shared cache would not hit anyway.

## 3. The time table and the guard

`./dev test` records each check's wall seconds, CPU seconds (all descendants) and the peak
RSS of its largest process (`tests/infra/measured.py --times`), and prints at its end a
table with the baseline next to each number (`tools/test_times.py report`). The table is
also written to `build/test-times/test-table.txt`, which the integrator copies into the
pass log. A check that took more than 10% and more than 5 s longer than in the baseline is
marked `SLOWER by N s` and listed in a summary line.

The baseline is the tracked file `tests/infra/test_times.txt`, the landing run's numbers of
the last pass, written only by the integrator:
`./dev -- python3 tools/test_times.py baseline build/test-times/test.txt > tests/infra/test_times.txt`.
It is seeded from logs/0021o-batch.log (no CPU column then).

The suite total line reports wall time, this run's CPU, the other processes' CPU during
the run (from `/proc/stat`), and `load_start=` and `load_end=` (from `/proc/loadavg`). The
time is not corrected for load; the line prints the load average at the start and at the end, and only a run with nothing else running is a number of record.

## 4. Controls (`./dev check-test-infra`, about 25 s)

Fake reference and game binaries (`tests/infra/fake_capture.py`) and three tiny movies in a
sandbox under `build/work/test-infra`:

1. cold cache: one reference run per movie; 2. warm: none, output byte-identical;
3. `SERIAL=1` equals parallel, warm and cold; `REFRESH=1` reruns every movie;
4-7. (a) one byte of one movie, the reference binary, the ROM, the frame count: each misses
exactly where it should; 8. the key depends on a tool file's bytes and on the arguments;
9. (b) a flipped bit in a stored file, an edited MANIFEST, a deleted file: detected,
captured again; 10. (c) a game change that alters picture hashes fails with a warm cache,
with its frames cached, and with `REFRESH=1`, with byte-identical output; 11. (b) a damaged
stored frame is detected when needed, result unchanged; 12. `verify` finds a flipped bit;
13. (h) two checkouts and a `REFRESH=1` writer on one cache at once: identical results,
both caches verify; 14. (g) `run_jobs` order, failure naming, `SERIAL=1` equality;
15. a `--plan` prefix: a change inside it fails, one past its end is not seen; 16. stamps:
an unchanged check is skipped with its last output, `FULL=1` runs it, a changed input runs
it, a FAIL leaves no stamp; 17. a suite over its budget prints `FAIL: <suite> budget` and
fails, `SERIAL=1` and parallel suites print the same checks' output; 18. the machine-wide
pool: six processes on two slots never hold more than two, a SIGKILLed holder's share
returns.

The display-lock control (`tests/infra/control_display_lock.sh`, ok 19 of the 22 controls
in `./dev check-test-infra`) runs on a private slot pool and never reads real memory in
its pair and holder cases: it sets `RISTAR_POOL_MEMORY_MB_FILE` to a private 5000 MB
reading and `RISTAR_POOL_WAIT_SECONDS=0.1`.  Four cases run, each printing its seconds:
`heavy-first` and `light-first` start a heavy and a non-heavy exclusive target one second
apart, `dead-holder` kills an exclusive holder and expects both waiters' shares back, and
`memory-gate` writes a private 1000 MB reading, waits for `MemAvailable=1000 MB below
3000 MB; waiting` with the job not started, raises the same file to 5000 MB, and expects
the job to start and print `; running`.  The memory hook and the poll interval are read
only when `RISTAR_SLOT_POOL` names a pool other than the checkout's shared pool
(`<git-common-dir>/ristar-slots`, fallback `build/.slots`): `tools/slot_pool.py`'s
`available_mb()` and `wait_poll_seconds()` always use `/proc/meminfo` and 20 s for the
shared pool or an unset pool, and `./dev` never sets either hook.  `tests/infra/check_control_display_lock.py`
(control 31 of `./dev check-test-suite-controls`) proves the private fake reading is read
while the shared-pool path with a fake 99999999 MB file still reads real `/proc/meminfo`.
Two planted faults run through the same control as ok 20 and 21: an outer-share dev whose
two exclusive waiters block each other fails `heavy-first`, and a pool that keeps a killed
holder's share fails `dead-holder`; each prints its `FAIL: control-display-lock` line and
is reported `planted fault caught`.

`./dev check-test-suite-controls` runs the runner's own controls on fake checks under
`build/work/controls_suite`: narrowed runs, random checks, declared nonzero counts, `FULL`
values, the `pictures` suite, the last line's counts, flake inputs, the load line and the
soak record.

## 5. The scheduler: one machine-wide pool (`tools/slot_pool.py`)

Every checkout of the repository shares one pool of 10 CPU slots (of the 12 threads) and a
6144 MB memory budget. Its state is a small file in the repository's git directory
(`<repo>/.git/ristar-slots/`, the only place inside the repository every worktree sees),
under an `flock`. `./dev` sets `RISTAR_SLOT_POOL` to it.

- A heavy `./dev <target>` holds the target's share (its line in `tests/infra/checks.txt`:
  CPU slots and MB; compiles 4 slots, unlisted targets 1 slot and 1000 MB) for as long as it
  runs. A suite holds nothing itself; each of its checks holds its own share.
- Work inside a command that holds a share takes further shares per job (`Slots`,
  `run_jobs`); the first job of a command runs in the share it inherited
  (`RISTAR_POOL_INHERITED`), so nested runners never wait on each other.
- A request from a process strictly below a holder in its process tree (a suite's check,
  its `make`, and the check's jobs are descendants of the suite; the holder process itself
  is not) is admitted ahead of queued waiters whenever the requested share fits the pool. A waiter that needs
  the whole pool, or a share larger than what is free while a holder lives, can therefore
  never block the holder's own children and deadlock the holder: the children run, the
  holder finishes and releases, and the queued waiter then runs. Ordinary unrelated
  waiters keep the arrival-order and 5 s backfill rules above (`tests/infra/control_pool_deadlock.py`,
  a private-pool control that fails on the old pool).
- Waiters are served in arrival order, with a bounded backfill: a waiter that fits
  may start ahead of its turn while every waiter before it has waited less than 5 s
  (`BACKFILL_SECONDS`), so slots do not stand idle behind a 4-slot compile, and the
  compile waits at most 5 s longer before the pool drains for it. A share larger than
  the whole pool is admitted when the pool is empty. A holder that died (SIGKILL, OOM)
  is noticed by pid and start time and its share returned.
- `./dev -- python3 tools/slot_pool.py show` prints the holders and waiters.
- Only a private pool may replace the memory reading: `RISTAR_POOL_MEMORY_MB_FILE`
  (integer MB) and `RISTAR_POOL_WAIT_SECONDS` (positive poll interval) are honoured only
  when `RISTAR_SLOT_POOL` names a directory other than the checkout's shared pool
  (`<git-common-dir>/ristar-slots`, fallback `build/.slots`).  The shared pool and an
  unset pool always read `/proc/meminfo` and keep the 20 s poll; `./dev` never sets either
  variable.
- Within one checkout the heavy lock still serialises commands that write its build tree;
  a suite takes it once for all its checks.
- A suite runs every check except the paced ones at `nice 10`: a paced game must wake on
  time (check-sdl-audio fails when its queue runs dry), throughput work need not.
- A suite's memory cap (`RISTAR_MEM_MAX`) is the budget plus 2 GB, 8 GB by default; other
  commands keep 5 GB.

What it replaced: AGENTS.md rule 10 said "never run two heavy builds at once", which every
agent had to honour by hand, and the per-checkout heavy lock was the only mechanism. The
memory weights were measured with `RISTAR_MEM_REPORT=1` and from the time table's peak RSS
column, rounded up.

## 6. Suites and their budget

`./dev test-<suite>` runs the checks of one suite (`tests/infra/checks.txt`, column SUITES)
through `tools/test_suite.py`:

1. `first` checks one at a time (`build`; `analyze`, which rewrites files others read);
2. every make prerequisite of the remaining checks in one `make -j4`, so no two checks
   build a shared file;
3. the remaining checks in parallel, longest first by the baseline, each holding its pool
   share, each check's output printed whole in table order.

It ends with the time table (section 3) and
`PASS: <suite> checks=<n> ran=<n> unchanged=<n> sampled=<n>[ (<check> seed=<s>, ...)] not_run=<list with a reason each, or none>`
or the same counts on the `FAIL: <suite> <checks>` line; `unchanged` counts checks served
from a stamp and `sampled` counts checks whose own PASS line contains `seed=`. For `test`,
`not_run` names every suite it leaves out (`test-pictures`, `test-web` and the other web suites with their reasons,
and `soak`). Past its budget it prints `FAIL: <suite> budget <wall s> > <budget>` and
fails. Each `./dev test-<suite>` has a 300 s budget (`TEST_BUDGET`), except `test-fast`
which has 120 s (`TEST_FAST_BUDGET`). `./dev test` runs every check at once with no
total budget (`--budget 0`): two clean `FULL=1 ./dev test` runs from no stamps both ended
all checks PASS and took 874 s and 840 s (time table wall 873 s and 840 s), so its measured
figure is the run-of-record figure and no 300 s total applies to it.
The time is not corrected for load; the line prints the load average at the start and at the end, and only a run with nothing else running is a number of record. `soak` writes
`build/test-times/soak.txt` when it ends (PASS or FAIL) with `commit=<sha> dirty=<yes|no>`,
`date=<UTC ISO time>` and its final line.

| suite | checks (seconds, source) | seconds (source) |
|---|---|---|
| `decomp` | build 1, prerequisites 2 (warm), check-hand-helpers 34, check-decomp-build 29, check-decomp-build-control 5, check-decomp-control 9, check-exact-pure 153, check-sync-lists 9, check-worklist 2, check-verify-leaf-cases 108 (CPU 484 s; all verifier-fixes-8, this checkout, FULL=1, load 7.6-8.8) | 161 (verifier-fixes-8, FULL=1, 9 checks ran; a cold `decomp` prerequisite adds about 155 s and took the suite to 320 s once, at load 4.8-7.6) |
| `decomp-verifier` | check-verify-leaf-mutants 126 (CPU 969 s; alone 144 s, CPU 1059 s, peak 1807 MB with its jobs; verifier-fixes-8, FULL=1, load 7.3-8.8) | 128 (verifier-fixes-8, FULL=1) |
| `decomp-hand` | check-hand 78.1 (older P3), check-deferral-empty 0.2 (older) | 78.1 (older) |
| `exact` | build 1.3 (older), check-deferral-empty 0.2 (older), check-ref-pictures-smoke-continue 92 (B2), check-ref-pictures-smoke-sample 114 (B2) | 207.5 (older + B2) |
| `exact-hand` | check-hand 78.1 (older P3) | 78.1 (older) |
| `exact-other` | check-movies 38.3 (older), check-capture-cache-controls 75.5 (older, P2), check-game-sound 14.2 (older), check-game-sound-control 16 (older, B1), check-timing-lead 20.0 (older), check-timing-lead-rig 23.2 (older) | 187.2 (older) |
| `exact-smoke-menu` | check-ref-pictures-smoke-menu 131 (B2), check-ref-pictures-smoke-rush 24 (B2), check-ref-pictures-smoke-time 23 (B2) | 178.0 (B2) |
| `exact-smoke-round1` | check-ref-pictures-smoke-round1 67 (B2), check-ref-pictures-smoke-continue_yes 82 (B2), check-ref-pictures-smoke-owner 99 (B2) | 248.0 (B2) |
| `exact-smoke-round2-held` | check-ref-pictures-smoke-round2_held 165 (range 0-29000, this checkout) | 166 (this checkout, cold) |
| `exact-smoke-round2-held-late` | check-ref-pictures-smoke-round2_held_tail 195 (range 29000-35400, this checkout) | 195 (this checkout, partial-cache capture) |
| `exact-smoke-round2-sound` | check-ref-pictures-smoke-round2_sound 210 (B2) | 210.0 (B2) |
| `fast` | build 1.3, check-analysis-unit 0.7, check-db 1.7, check-cycles 1.3, check-deferral-empty 0.2, check-game-objects-selftest 2.3, check-game-objects 7.8, check-platform-core 0.8, check-platform-sched 3.0, check-platform-vdp-io 0.9, check-platform-render 0.3, check-ram-trampoline 0.8, check-sync-lists 6.4, check-worklist 2.5, check-clean 0.7, check-local-kept 2.0, check-test-infra 11.7, check-landing-gate 33, check-landing-gate-rom 2, check-rom-scan-tree 3 (all older/B1), check-test-suite-controls 8.1 (B3) | 90.5 (older/B1 + B3) |
| `pictures` | check-core-selection 225 (B2; includes cached core-measure prerequisite) | 225.0 (B2) |
| `platform` | build 1.3, check-platform-core 0.8, check-platform-sched 3.0, check-platform-vdp-io 0.9, check-vdp-render 15.5, check-vdp-render-control 1, check-platform-render 0.3, check-ram-trampoline 0.8, check-timing-vectors 1.6, check-rig-defer 9.5, check-backend-sdl 11.5 (all older/B1) | 46.2 (older) |
| `play` | build 1.3 (older), check-backend-sdl 11.5 (older), check-play 49 (B2) | 61.8 (older + B2) |
| `play-audio` | check-sdl-audio 108.5 (older), check-build-id 8 (older, B1), check-trap-report 29.2 (older) | 145.7 (older) |
| `play-input` | check-play-timeline-control-dev-shell 106 (speed-3e, FULL=1, load 0.49), check-sdl-input 121 (speed-3e, FULL=1; about 16 s of work after waiting for the exclusive dev-shell part), check-sdl-audio-split 0 (speed-3e) | 123.9 (speed-3e, FULL=1; exclusive checks run one after another) |
| `play-session` | check-session-playback 49 (B3, load 2.13), check-session-pacing 38 (B3, load 1.37), check-session-exit 10 (B3, load 1.31), check-session-signals 25 (B3, load 1.41) | 122.0 (B3, sum; exclusive checks run one after another) |
| `play-timeline` | check-play-timeline-control-game-start 171 (speed-3e, FULL=1, load 1.00) | 172.6 (speed-3e, FULL=1) |
| `repro` | check-reproducible-build 236, check-reproducible-build-control 0 (this checkout, FULL=1) | 237 (this checkout, FULL=1; 2 checks ran; an earlier try was 244) |
| `translate` | build 1.3, analyze 16.0, check-analysis-unit 0.7, check-db 1.7, check-cycles 1.3, check-decode 1.6, check-difftest-selftest 5.8, check-difftest 16.1, check-translate 148.6, check-callgraph-tables 3.6, check-clean-build 8.7, check-verify-tree 65.6, check-ramcode 3.5, check-deferral-empty 0.2, check-game-objects-selftest 2.3, check-game-objects 7.8 (all older) | 284.8 (older) |
| `translate-surface` | check-indirect-surface-low 19 (B3, load 1.16), check-indirect-surface-mid 12 (B3, load 1.62), check-indirect-surface-high 22 (B3, load 2.90), check-indirect-surface-top 21 (B3, load 4.16) | 74.0 (B3, sum of parts; suite not run) |
| `web` | web-check 163.4 (B3, load 4.14) | 163.4 (B3) |
| `web-module` | check-web-side-emcc 27, check-web-side-rust 27, check-web-translator 12, check-web-wasm-emit-rom-free 52 (2026-12-21, load 1.7) | 80 (2026-12-21) |
| `web-emit` | check-web-wasm-emit 237 (2026-12-19) | 237 (2026-12-19) |
| `soak` | check-session 308.2 (older), check-play-timeline-control 272.4 (speed-3e), check-indirect-surface 391.3 (older), check-movies-long, check-movies-long-floor 440 (this checkout), check-ref-pictures-corpus, check-hand-corpus, check-core-coverage, check-pin-controls, check-stamp-inputs | over by design (exempt) |

What you touched -> which suite to run before you report (`test-fast` always):

| you changed | run |
|---|---|
| `tools/translate.py`, `tools/m68k/`, `db/` | `test-translate`, `test-fast` |
| `src/platform/` (not SDL) | `test-platform`, `test-fast`, and the `exact` and `exact-smoke-*` suites (the core parts and the sample) |
| `src/platform/backend_sdl.c`, `play`, `tests/sdl/`, `tests/session/`, `tests/play/` | `test-play`, `test-play-input`, `test-play-timeline`, `test-play-session`, `test-play-audio` |
| `src/game/hand/`, `candidates/`, `tools/verify_leaf.py`, `tools/hand_accept.py`, `tests/verify_leaf/` | `test-decomp`, `test-decomp-verifier`, `test-decomp-hand`, `test-exact-hand` |
| `web/`, `src/platform/backend_web.c`, `mk/web.mk` | `test-web` |
| `translator/` | `test-translator`, `test-web-module`, `test-web-emit`, `test-fast` |
| `mk/wasm_side*.mk`, `mk/web_translator.mk`, `tests/web/` | `test-web-module` |
| `movies/`, `tests/ref_pictures/` floors | the `exact` and `exact-smoke-*` suites (the core parts and the sample); the whole corpus at landing with `./dev suites-record WHOLE_CORPUS=1` |
| `oracle/` | `test-translate` (difftest), the `exact` and `exact-smoke-*` suites |
| `tools/run_jobs.py`, `tools/test_suite.py`, `tests/infra/`, `mk/test.mk`, `dev` | `test-fast` |

A new check gets a line in `tests/infra/checks.txt` with its measured cost and its suite
(AGENTS.md rule 17); a check that would push its suite past 300 s is split by area, never trimmed,
and if it still does not fit it is made parallel (section 1a), cached (section 2), stamped
(section 7) or sampled (section 8).

All 23 suites except `soak` are at or under 300 s by the stored figures above; the run of
record must replace every figure in this table that is not marked B3 (and re-measure the
B3 ones) with its own `build/test-times/suites-record.txt` numbers.  `decomp` and `repro`
are split by area, and so is `check-verify-leaf` (accepted, seed and open cases and the
self-checks in `decomp`; mutants and controls in `decomp-verifier`, after the landing of
739c669 ran `decomp` at 298 s with check-verify-leaf 295 s of it); the held suite is split into two frame-range checks in two suites:
`0-29000` and `29000-35400`, frames 29000+6400=35400, equal floors 23409+2=23411,
within-64 floors 23620+24=23644, matching the old line's 35400 frames and floors
23411/23644; the tail check replays the earlier frames to reach its range and its suite
stays under 300 s.  With a cold capture, the early check took 166 s wall and the tail
check 195 s wall; the tail check fails on a planted difference in its last range
(frame 29274: equal 1 < floor 2).

The long-movie floor is sound-only: `tests/ref_pictures/floors_long_sound.txt` holds
`long/owner_round2_20261215 90273 90273` (90,273 of 90,273 frames equal and within 64 pixels of
the reference), while `tests/ref_pictures/floors_long.txt` has no held floor for it
because the held configuration first differs at frame 17,296 and is parked.  Until this landing
no landing replayed any long movie: `check-movies-long` ran only in `./dev soak`, which neither
`./dev test` nor `suites-record` runs (`tools/test_suite.py:330` leaves `soak` out of
`suites-record`, and `tools/test_suite.py:497` leaves it out of `test`).  `check-movies-long-floor`
checks the owner movie in about 440 s.  Both long-movie checks stay in `soak`, outside the 300 s
budget of the timed suites, and the manifest of every FULL landing names `check-movies-long` and
`check-movies-long-floor` as checks of their own, starting with this landing; hand and documents
landings do not run them; the movie is never trimmed.

### The run of record: `./dev suites-record`

`./dev suites-record` (`tools/test_suite.py suites-record`, target in `mk/test.mk`) runs
every suite except `soak`, one after another, never two at once, with `FULL=1` and with no
stamps (section 9). For each suite it records wall seconds, the load average and
`MemAvailable` at its start, the number of reference captures that suite made
(`captures_made=<n>`, the sum of its checks' `reference captures: ... captured=<n>` fields)
and its last line in `build/test-times/suites-record.txt`; the same `captures_made=<n>`
total appears at the end of its final line. It prints that table and prints the path of the
file (`suites-record: table written to ...`). Its first line is
`state: build=<present|absent> core_measure=<present|absent> capture_cache_entries=<n>`
(section 9). It judges each suite against 300 s fixed, prints `budget=300`, and FAILS when a
different budget was asked for; an explicit tiny budget is a failure, not a way to shorten the
record. It ends with one line:

```
PASS: suites-record suites=<n> checks=<n> distinct=<n> executed=<n> listed=<n> budget=300 over_300=none unchanged=0 whole_corpus=<PASS|not_run> hand_corpus=<PASS|not_run> total_s=<n> captures_made=<n>
FAIL: suites-record suites=<n> checks=<n> distinct=<n> executed=<n> listed=<n> budget=300 over_300=<list|none> failed=<list|none> unchanged=<n> whole_corpus=<PASS|FAIL|not_run> hand_corpus=<PASS|FAIL|not_run> total_s=<n> captures_made=<n>
```

`checks=` and `listed=` count memberships across the suites it ran; `distinct=` counts distinct
check names; `executed=` counts checks actually run; `unchanged=` counts checks served from a
stamp (always 0 in the record, and the record FAILS when it is not 0). Without an argument it
leaves the whole corpus out and prints `whole_corpus=not_run`; with `WHOLE_CORPUS=1` it also runs
`check-ref-pictures-corpus` after the suites, records its seconds and last line in the table (not
counted in `over_300`) and prints `whole_corpus=PASS` or `whole_corpus=FAIL`. With `HAND_CORPUS=1`
it also runs `check-hand-corpus` and prints `hand_corpus=PASS` or `hand_corpus=FAIL`. `WHOLE_CORPUS`
and `HAND_CORPUS` accept `1` or empty; any other value is an error, not `not_run`. A failing check
is named in `failed`, a suite over 300 s in `over_300`, and any failure makes the final line FAIL
and the exit code 1. Controls 18-28 in `tests/infra/controls_suite.sh` exercise failing checks, an
over-budget suite, the whole-corpus and hand-corpus stand-ins, the stamp adversary, the fixed
budget, invalid arguments and the other rules above (never the real corpus).

The record is taken WARM: after `./dev build core-measure` and with the capture cache filled.
`./dev test-warm` reaches that state in one command: it builds, runs `core-measure`, and
replays the whole corpus once so the reference capture cache holds the hashes and differing
frames every planned prefix can ask for (a planned prefix is served from the longer
whole-movie entry). On this checkout, with `core-measure` already cached, `./dev test-warm`
took 667 s (load_start=11.68, MemAvailable=5556 MB; another worker ran a compiler during it,
so this is not a quiet-machine measurement). A cold checkout pays the build, `core-measure`
and this capture/corpus work; the record's own suites then make no reference captures
(`captures_made=0`).
Stamps are never used by the record. The 300 s budget means a warm run on a quiet machine; a
cold checkout pays the build, core-measure and capture work inside the suites and is not the
300 s figure.

`./dev quiet-machine` (`tools/quiet_machine.py`) is the quiet-machine test: it prints
`quiet-machine busy=<n> kinds=<name:count,...>` and exits 0 only when no process is actually
executing the leaf verifier, the play check, a suite or record run, `make test`, or a landing.
It decides from each process's executable and script argument in `/proc/<pid>/cmdline`, never
from a substring of a joined command line, so a shell waiting with those names in its
arguments is not counted. It is the test used before a run of record and before a landing's
`land` command. In main, run it before `check-play` as well.

### What gates a landing

The whole corpus, every frame of every movie in both configurations (`./dev suites-record WHOLE_CORPUS=1`), gates every landing: it is part of the entry-condition run and must be green on the assembled tree before main moves. It may be skipped only when every path the pass changes is a document (`docs/`, `*.md`) or a test of another component (under `tests/`, but not `tests/ref_pictures/` and not `tests/infra/`); the landing line then says `whole_corpus=not_run` in those words. A pass that changes anything under `src/`, `tools/`, `db/`, `mk/`, `oracle/`, `movies/`, `tests/ref_pictures/`, `tests/infra/` or the build configuration (`Makefile`, `dev`, `flake.nix`, `flake.lock`) never skips it. `./dev soak` keeps its background run as well; no acceptance rests on soak. A pass that changes anything under `src/game/hand/` or the hand-comparison tools also runs `HAND_CORPUS=1`.

The landing line carries `whole_corpus=PASS` or `whole_corpus=not_run`; a `FAIL: suites-record`
line or a missing `whole_corpus=` or `hand_corpus=` field stops the landing. `./dev suites-record
WHOLE_CORPUS=1 HAND_CORPUS=1` is the entry-condition run when the pass touches hand code as well.

`check-ref-pictures-corpus` today covers all 22 movies named in
`tests/ref_pictures/floors.txt` and `tests/ref_pictures/floors_sound.txt`, every frame
of each in both configurations `held` and `sound`: 251,110 frames per configuration,
502,220 frame replays in total (tools/ref_pictures.py `main()` lines 438-444 build
each configuration at `movie_frames(movie)` and `process_movie` lines 317-397 runs
that many frames; the last line is `PASS: check-ref-pictures held=... sound=...`,
line 494). Nothing is missing: both floor files list the same 22 movies and the corpus
path has no `beyond` entry, so every frame of every movie is run in both
configurations. `soak` keeps its background whole-corpus run; `pictures` now contains
only `check-core-selection` (225 s B2) and its summary line says
`scope="core-selection check only, replays no frame; the core parts and the sample are in the exact and exact-smoke-* suites; the whole corpus is ./dev suites-record WHOLE_CORPUS=1 or ./dev check-ref-pictures-corpus"`
(tools/test_suite.py).

### Splits and display locks in B3

- **check-session / play-session.** `tests/session/check_session.sh` (parts selected by
  its 10th argument; `--list-cases PART` lists them) and `mk/session.mk` split the 11
  cases into four disjoint areas: `check-session-playback` (long, mixed; 2 cases,
  6,200 replayed frames, 49 s B3 at load 2.13), `check-session-pacing` (paced, stall,
  asleep; 3 cases, 1,900 frames, 38 s at load 1.37), `check-session-exit` (ctrlq,
  close; 2 cases, 1,602 frames, 10 s at load 1.31) and `check-session-signals` (sigint,
  sigterm, sigsegv, sigkill; 4 cases, 3,999 frames, 25 s at load 1.41). Before:
  `long paced stall asleep ctrlq close mixed sigint sigterm sigsegv sigkill` (11);
  the union of the four lists is the same 11 names with an empty `diff` and no name in
  two parts; cases sum 2+3+2+4=11 and replayed_frames 6,200+1,900+1,602+3,999=13,701.
  The original whole target `check-session` is unchanged and registered in `soak`.
- **check-play-timeline-control / play-input, play-timeline (speed-3e).** In the entry
  run of pass 0024 `play-input` took 295.2 s of its 300 s: `check-play-timeline-control`
  (278 s; it runs check-play's cases once per planted stall, and each planted case
  waits the full 55 s on purpose) and `check-sdl-input` (about 16 s of work) are both
  exclusive, so the second waited for the first.  `tests/play/check_play_timeline_control.sh`
  (its 5th argument names the part, `game-start` or `dev-shell`; without it the script
  runs both, as before) and `mk/play.mk` split it by planted case: `check-play-timeline-control-game-start`
  (planted `game_start:i_sigsegv`, then the whole check's 60 s wait; 12 `case` lines;
  169 s alone at load 0.81) in the new suite `play-timeline`, and
  `check-play-timeline-control-dev-shell` (planted `dev_shell:i_sigterm`; 11 `case`
  lines; 114 s alone at load 1.12) in `play-input`.  Both parts keep the whole check's
  `exclusive` mark; they sit in two suites, which the record runs one after another, so
  they never wait for each other inside one timed suite.  The whole check's 23 `case`
  lines are the parts' 12+11, the same lines in the same order; the script's assertions
  are 15 before and after.  `tests/infra/check_control_timeline_parts.py` (control 37 of
  `check-test-suite-controls`) fails when a planted case of the whole check is run by
  no part or by two; it catches a planted script whose dev-shell part runs nothing and
  one whose game-start part also runs the dev_shell plant.
  The original whole target `check-play-timeline-control` is unchanged and registered in `soak`.
- **check-indirect-surface / translate-surface.** `tests/indirect_surface/selftest.py`,
  `tests/indirect_surface/check_part.py` and `tools/indirect_surface.py` split it into
  four registered checks by site address range, each verifying the whole database and
  reporting its range plus a disjoint slice of the selftest cases: `-low` 0-0x30000
  (216 sites, 15 cases, 19 s B3 at load 1.16), `-mid` 0x30000-0x40000 (162 sites, 8
  cases, 12 s at load 1.62), `-high` 0x40000-0x50000 (156 sites, 16 cases, 22 s at
  load 2.90), `-top` 0x50000-0x1000000 (125 sites, 15 cases, 21 s at load 4.16).
  Selftest cases before 54, after 15+8+16+15=54. The parts' final lines sum to the
  old line: sites 216+162+156+125=659, proven 10+8+2+38=58, structural
  187+147+149+78=561, sibling_excused=0, exceeding_writer 17+1+4+5=27, crash_excused
  2+6+1+1=10, observed_only=3, speculative=0, unknown=0, hand_reviewed=1,
  spec_one_past_end 138+130+134+70=472; cases 15+8+16+15=54. The original whole target
  `check-indirect-surface` is unchanged and registered in `soak`.
- **exact-smoke-round2-held.** It was split by frame range into two checks in two
  suites, keeping `tests/infra/core_segments_smoke_round2_held.txt` line 1 as
  `play_round2_1 held 35400`: `exact-smoke-round2-held` runs `0-29000` (frames 29000,
  equal floor 23409, within-64 floor 23620) and `exact-smoke-round2-held-late` runs
  `29000-35400` (range 29000-35400, frames 6400, equal floor 2, within-64 floor 24);
  frames sum to 35400 and floors to 23411/23644, the old check's counts.  `core_plan.py
  --range START:END` emits a sixth plan field START; `ref_pictures.py` compares only
  `[START,END)`, reports `range=START-END` and range sums, and on a partial cached
  reference capture treats a missing frame range as a capture miss in parallel with the
  game.  The record's suite clock starts at `tools/test_suite.py:365-376` before its
  subprocess; inside `test_suite.py` the clock starts at `:505-532` before the first build
  check and prerequisites, so `./dev build` (`tests/infra/checks.txt:25`) and the cold
  `./dev decomp` prerequisite of `check-decomp-build` (`mk/decomp.mk:150-158`) are inside
  `decomp`'s 300 s, while `repro`'s checks have no make prerequisites
  (`mk/reproducible.mk:3-7`).
- **Private displays / window stand-ins (10/10 locked).** Every registered check that
  opens a private display or a window stand-in now runs through
  `python3 tools/slot_pool.py exclusive <label> -- ...` (which waits for
  `MemAvailable >= 3000 MB`, then takes the whole pool; it also completes the share of
  an outer holder in `tools/slot_pool.py` lines 167-225): `check-play`
  (mk/play.mk:10), `check-backend-sdl` (mk/backend_sdl.mk:13), `check-sdl-input`
  (mk/sdl_input.mk:28), `check-sdl-audio` (mk/game_sound.mk:31), `check-trap-report`
  (mk/trap_report.mk:66), `check-session` (mk/session.mk:24),
  `check-session-playback` (mk/session.mk:28), `check-session-pacing`
  (mk/session.mk:32), `check-session-exit` (mk/session.mk:36) and
  `check-session-signals` (mk/session.mk:40). Their `tests/infra/checks.txt` lines carry
  the `exclusive` marker so a suite does not take a pool share while the check itself
  takes the exclusive one. An `exclusive` request that starts under an inherited pool
  share, for example `./dev --heavy -- make <target>`, prints one line naming the safe
  form `./dev <target>` before it waits, because the display lock would otherwise wait
  for a share the outer command already holds.
- **Missing figures (B3).** Measured once and stored in `tests/infra/test_times.txt`:
  `check-test-suite-controls` 8.1 s (CPU 8.0 s, peak RSS 24 MB, load 5.28,
  MemAvailable 4062 MB) and `web-check` 163.4 s (CPU 310.7 s, peak RSS 558 MB, load
  4.14, MemAvailable 3050 MB).

### Check targets of 27b9525's `mk/test.mk`

Every one of the 43 check targets named in `git show 27b9525:mk/test.mk` (`TEST_CHECKS`)
has a line in `tests/infra/checks.txt`; none is MISSING.

| target | tests/infra/checks.txt line | suites |
|---|---|---|
| check-analysis-unit | 25 | translate,fast |
| check-db | 26 | translate,fast |
| check-cycles | 27 | translate,fast |
| check-decode | 28 | translate |
| check-difftest-selftest | 29 | translate |
| check-difftest | 30 | translate |
| check-platform-core | 40 | platform,fast |
| check-hand-helpers | 60 | decomp |
| check-platform-sched | 41 | platform,fast |
| check-platform-vdp-io | 42 | platform,fast |
| check-backend-sdl | 48 | platform,play |
| check-play | 55 | play |
| check-local-kept | 66 | fast |
| check-vdp-render | 43 | platform |
| check-ramcode | 36 | translate |
| check-ram-trampoline | 45 | platform,fast |
| check-worklist | 62 | decomp,fast |
| check-game-objects-selftest | 38 | translate,fast |
| check-game-objects | 39 | translate,fast |
| analyze | 24 | translate |
| check-translate | 31 | translate |
| check-indirect-surface | 32 | translate |
| check-callgraph-tables | 33 | translate |
| check-clean-build | 34 | translate |
| check-sync-lists | 61 | decomp,fast |
| check-verify-tree | 35 | translate |
| check-verify-leaf | 63 | decomp |
| check-rig-defer | 47 | platform |
| check-hand | 64 | decomp,exact |
| check-movies | 49 | exact |
| check-platform-render | 44 | platform,fast |
| check-ref-pictures-smoke | 50 | exact |
| check-game-sound | 52 | exact |
| check-sdl-audio | 58 | play |
| check-sdl-input | 56 | play |
| check-session | 57 | play |
| check-trap-report | 59 | play |
| check-timing-lead | 53 | exact |
| check-deferral-empty | 37 | translate,exact,fast |
| check-timing-vectors | 46 | platform |
| check-timing-lead-rig | 54 | exact |
| check-clean | 65 | fast |
| check-test-infra | 67 | fast |

## 7. Stamps: skipping checks whose inputs did not change

`tests/infra/check_inputs.txt` lists, for some checks, every file they read (files,
directories, globs). Before such a check runs, `tools/stamp_inputs.py key` hashes the
content of every matched file; when the hash equals the stamp the check left at its last
PASS (`build/test-stamps/<check>`), the suite prints that PASS's output under the line
`<check>: inputs unchanged since its last PASS (stamp ...); FULL=1 runs it` and does not
run it. A FAIL deletes the stamp. `FULL=1`, `FULL=yes` and `FULL=true` run every check and
refresh the stamps; `FULL=` empty or `FULL=0` use stamps; any other `FULL` stops with
`FAIL: FULL has the unknown value <v>`. A narrowed run (any of `ONLY SEED VERIFY_SEED
VERIFY_SEED_FILE VERIFY_SEED_INDEX MOVIE MOVIES REFRESH SERIAL SAMPLE_SEED RISTAR_CHECK_GEN
RISTAR_JOBS RISTAR_MEM_BUDGET_MB` set) writes no stamp and deletes nothing; their values
are part of the stamp key, so a full run never honours a narrowed stamp. Only checks whose
result is a pure function of files are listed (no random sample, no wall-clock pacing);
a check marked `random` in `tests/infra/checks.txt` is never stamped, and
`check-verify-leaf` is not in the list. Every line of `tests/infra/check_inputs.txt`
lists `flake.nix` and `flake.lock`, so a compiler change through the flake invalidates
every stamp. A check may declare count fields of its PASS line (`nonzero=...` in
`tests/infra/checks.txt`): the suite fails it with
`FAIL: <check> passed but checked nothing: <field>=<value>` when a declared field is
missing or zero (for `a/b`, the denominator is zero). The lists are proved complete by
`./dev check-stamp-inputs` (in
`soak`): it runs each stamped check under `strace -f` and fails on every file inside the
repository the check opened for reading without having written it first, that no pattern
covers (files `make` itself opens to decide what to rebuild are not the check's inputs; a
`__pycache__` file stands for its source). Its first run found that every check reads
`src/game/replacements.txt` through the Makefile's `$(shell ...)`.

`tests/infra/check_control_inputs.py` (control 21 of `./dev check-test-suite-controls`)
also requires every stamped check's inputs line to cover every file its make rule depends
on: prerequisites are followed transitively through the `make -pn` database, paths under
`build/` are followed to their own prerequisites, tracked files are leaves, and each such
file must lie under a path of the inputs line; otherwise it prints `FAIL: <check> depends
on <path> but its inputs do not cover it`. Every tracked script or program file a stamped
check's recipe names as a word on its command lines (from `make -pn`, after variable
expansion) must lie under one of its inputs line's paths, or it prints `FAIL: <check> runs
<path> but its inputs do not cover it`. A stamp key is the SHA-256 of the check's name,
the stamp settings and every file matched by its inputs line (every file under a directory
path, tracked or not), except that a directory named `__pycache__` and files ending
`.pyc` never enter the key.

Each check that writes scratch files owns a directory under `build/work/` named for the
check, so checks in one suite can run side by side without sharing a work path.

## 8. Core, sample and pinned regressions instead of the whole corpus

The whole corpus is compared exactly in `soak`, registered there only as `check-ref-pictures-corpus` replaying every frame of every movie in both configurations. The nine `check-ref-pictures-smoke-*` core parts plus `check-ref-pictures-smoke-sample` are its representative subset in the timed suites (the `exact` and `exact-smoke-*` suites): menu 24,800, rush 7,800, round1 21,000, time 4,800, continue 36,500, continue_yes 18,600, round2_held 35,400, round2_sound 36,400 and owner 15,000 frames (200,300 of 502,220 corpus frames), plus the seeded sample drawn only from windows outside the core (the union of the nine core part files), each sampled window still replayed from frame 0; each PASS line carries `replayed=<frames> of 502220` (tools/ref_pictures.py `sample_suffix()`), the core parts print no unused seed and are not counted as `sampled`, and the `pictures` suite runs only `check-core-selection` and its summary line says `scope="core-selection check only, replays no frame; the core parts and the sample are in the exact and exact-smoke-* suites; the whole corpus is ./dev suites-record WHOLE_CORPUS=1 or ./dev check-ref-pictures-corpus"`.

check-ref-pictures used to replay every movie whole in both configurations (about 250,000
game frames, 1,350 CPU-s with a warm reference cache). It now replays three kinds of
prefix (a replay starts at frame 0 until snapshots exist), planned per run by
`tools/core_plan.py` (`build/check-ref-pictures/plan.txt`):

- **Core** (`tests/infra/core_segments.txt`): the prefixes chosen by greedy weighted set
  cover (`tools/segment_coverage.py select`) so that together they execute everything the
  whole corpus executes, on six dimensions: instruction addresses, functions,
  hardware-access instructions, indirect transfers (site -> target of every
  jmp/jsr through a register or table and every rts), conditional-branch directions, and
  scenes (game mode word FFEA00 and scene byte FFE57D, sampled every 60 frames). Each step
  takes the (movie, configuration, prefix end) with the most new elements per added frame;
  windows are 600 frames. `./dev check-core-selection` (in `pictures`) first runs
  `core-measure` (keyed by this build's trace binary and the movie, so it measures when
  needed) and then recomputes the corpus coverage from that measurement; it fails when the
  core no longer covers the corpus on every dimension, when a movie was added or changed
  since it was measured, or when the union of the nine core part files is not exactly
  `tests/infra/core_segments.txt` (a segment missing, extra or twice; `tests/infra/check_core_parts.py`).
  `./dev core-select` regenerates the core and strata files. `./dev check-core-coverage` (in soak)
  measures the build under test and checks against that.
- **Sample**: windows outside the core (the union of the nine core part files), drawn without
  replacement, first one per stratum (configuration x movie origin [owner, scripted, recorded]
  x scene) in random order, then uniformly, until 12,000 extra frames; each sampled window is
  still replayed from frame 0 in the sample part. The seed is printed in the plan's first line
  and in the run's output (`plan: seed=S ...`); `SAMPLE_SEED=S` repeats a run exactly.
- **Pinned** (`tests/infra/pinned.txt`): prefixes that once trapped or diverged, always
  run: the bonus-area trap (004982 -> 0049B2, user_round1_clear to 10,400), the attract-loop
  trap (03467C -> 03469C, idle to 20,100), the frame-414 sound divergence (level1 sound to
  600). The round 2-1 flood trap (045F1E -> 045F46) is pinned when its movie lands.

Each prefix is held to floors computed from `tests/infra/equal_frames.txt`, the per-frame
result (equal / within 64 px / different) of the last landed whole-corpus run: the prefix
must keep at least as many equal and near frames as that run had inside it. A pin past
the end of its corpus movie has no picture floor beyond it; it must run without a trap.
`./dev soak` runs the whole corpus against the old whole-movie floors and writes the new
map; the integrator copies it at landing as it does the time baseline.

check-hand plans the same way with its own core: `segment_coverage.py cover <shipped
functions>` gives the prefixes that execute everything the corpus executes inside the
shipped functions (instructions, branch directions, hardware accesses, indirect
transfers out of and into them; today attract frames 0-600 cover both), then
`core_plan.py plan --core <that> --pinned none --configs sound` adds a seeded sample of
12,000 frames. The decompiled build and the exact build are compared on those prefixes only,
and the trace counts are taken on them; the rig trace-compare on idle 3000 and level1
3600 is unchanged. `./dev check-hand-corpus` (in soak) compares every movie whole, as
check-hand did before; `MOVIES="a b"` still replays those movies whole.

The coverage is measured by `./dev core-measure` (build/ristar-trace with an instruction
dump; about 30-40 minutes of CPU for the corpus when nothing is cached) and cached by content
hash of the trace binary, the ROM, the movie and the function table; `check-core-selection` and
`check-hand` have it as a make prerequisite, and a warm cache makes it quick. The newest
measurement of each version of each movie
is also kept in `<repo>/.git/ristar-coverage/` (`./dev` sets `RISTAR_COVERAGE_LATEST`),
so every worktree uses it: a fresh worktree needs no measurement, and a worktree whose
movie differs fails check-core-selection until `./dev core-measure` measures that
version. `./dev -- python3 tools/segment_coverage.py which FN...`
lists, per function, every movie that executes it and the shortest prefix that does: the
replays a per-candidate gate needs.

### What the sampled suite can miss
- A defect that shows only in frames outside the core and the pins (the core executes
  every instruction, transfer and branch direction of the corpus, but not every
  combination of state at them: a wrong value that only matters in a later window of the
  same movie). The sample finds such a defect with the probability printed in each run's
  plan line; `./dev soak` always finds it.
- A defect in timing that only accumulates over a long run (a drift that crosses a frame
  boundary after 10,000 frames): the core keeps the long movies' prefixes only as far as
  they add coverage.
- Anything no movie reaches: the corpus itself bounds every check, sampled or not.
- A fault that changes RAM, VRAM or sound state but no picture, after frame 600 of every
  movie and outside the idle 3000 / level1 3600 rig trace: check-ref-pictures compares
  pictures only, check-movies compares every column for 600 frames only (unchanged from
  before), and check-hand compares the decompiled build with the exact build, which share
  the platform.
- check-hand is reduced to a sample: the shipped functions' cover plus a 12,000-frame
  sample instead of every movie whole.
- check-core-selection needs a stored coverage measurement of the current movies and trace
  binary; a changed movie fails it until `./dev core-measure` measures that version.
- Stamps: a check whose inputs are unchanged is not run again, unless the run is the record
  (section 9) or a seeded/random check (never stamped).

### Checked less
These are checked less by ./dev test than before; soak and the whole-corpus landing gate (`./dev suites-record WHOLE_CORPUS=1`) run the picture comparisons whole, and nothing compares sound, RAM or video memory after frame 600 of a movie.
1. **check-ref-pictures.** Every movie whole in both configurations (502,220 frames across 22 movies)
   becomes the core (200,300 frames in 16 segments, covering every instruction, branch direction,
   indirect transfer, hardware access and scene the corpus executes), a 12,000-frame seeded
   sample drawn only from windows outside the core, and 4 pins. The nine core parts replay
   200,300 frames and the sample plans its own prefixes from frame 0; its PASS line is not
   counted as sampled with an unused seed. The whole corpus runs as `check-ref-pictures-corpus`
   in soak and at landing with `WHOLE_CORPUS=1`.
2. **check-hand.** Decompiled against exact on every movie whole becomes the shipped functions'
   cover (attract 0–600) plus a 12,000-frame sample. The executions table is counted over
   the planned prefixes. The whole corpus runs as `check-hand-corpus` in soak and at landing
   with `HAND_CORPUS=1` when the pass changes `src/game/hand/` or the hand-comparison tools.
3. **check-core-selection** in `pictures` checks against this build's own measurement (its
   `core-measure` prerequisite measures with this build's trace binary) and enforces that the
   nine core part files' union is exactly `tests/infra/core_segments.txt`. `check-core-coverage`
   in soak measures this build again.
4. **Stamped checks** are skipped when their traced inputs are unchanged, unless `FULL=1`; the
   record never uses stamps and the rule is section 9.
5. **A blind spot, unchanged from before:** a fault visible only in RAM, VRAM or sound
   after frame 600 and outside idle/level1 is seen by no check in the suites.
   check-movies compares only 600 frames, and ref-pictures compares pictures only.

### When soak finds a miss
1. The soak's FAIL names the movie, configuration and frame counts; rerun that one movie
   with `./dev check-ref-pictures-corpus MOVIE=<movie>` to confirm.
2. Pin it: add `<movie> <config> <first frame that differs + 600> <why>` to
   `tests/infra/pinned.txt`, so every later run replays it.
3. Fix the defect; the pin stays as a regression.
4. If the miss shows a coverage element the dimensions above do not capture, record it in
   this section and add the dimension to `tools/segment_coverage.py`.

### Snapshots: not consumed by the timed suites (300 s budget)
The snapshot facility (delivered, not landed; review 0017: ADOPT WITH CHANGES) lets a run
start at a resumable instant near frame N. Review 0017 showed that a window started from a
snapshot another build made hides a fault the build under test commits before N. A
planted RAM fault at frame 500 got a clean build's certified snapshot from the store and
matched the reference in every column from frame 1000. So the rule here is that a
window's starting state must come from the build under test, never from a stored
snapshot of another build.

What that costs: the build under test must run from power-on to N to make its own
snapshot. A sampled window beyond the core then costs its prefix, which is what it
costs today. Windows save time only when the same build runs the same window again, for
example `./dev test` after `./dev test-exact` with no rebuild, or a rerun with
`SAMPLE_SEED`. "Proven equal" does not help the sample: proving that a stored state
equals the build's own state at N needs the build's own state at N, and that needs the
same run from power-on. So check-ref-pictures and check-hand consume no snapshots. Every
replay in the timed suites (300 s budget) starts at power-on: the core, the sample and the pins.
When the facility lands with its MF1-MF4 fixes, the planned use is:
- the core runs save snapshots at chosen frames (saving does not change a run), keyed on
  the SHA-256 of the game binary, the configuration, the ROM and the movie;
- a later run of the same binary resumes sampled windows from them;
- check-snapshots itself joins test-exact as one job per (movie, configuration,
  instant) through the runner, sampled like the windows. It measured 358 s wall alone in
  review 0017, too much to run whole in a 300 s suite.

What a window cannot see by construction is a defect that acts before its start
(review 0017, "What a windowed check cannot see"): boot, loads and play before N; lasting
or accumulated effects of an earlier fault; dormant state; paths reached only through the
earlier history; stretches with no instant (boot, loads, boss rush after 2760). The
from-power-on runs that cover them, on every build, in test-exact:
- check-ref-pictures' core: 16 segments, 200,300 frames, through boot, menus, scene loads
  and play, in both configurations. They execute every instruction, branch direction,
  indirect transfer, hardware access and scene of the corpus.
- check-movies: every movie, both configurations, the first 600 frames, game against rig
  in all six columns (fb, ram, vram, cram, vsram, regs).
- check-hand's rig trace-compare with time on idle 3000 and level1 3600.
- The pins, which run from power-on.

A RAM-only fault that never reaches the picture, after frame 600 and outside idle/level1
trace-compare, is caught by none of these (as before this work: check-movies was already
600 frames). It is in the list below.

### Planted-fault controls (2026-12-10, a scratch build, not in the repository)
A copy of the tree whose `run_frame_done` XORs all of VRAM with 0x5A at frame
`RISTAR_PLANT_FRAME`. Without the variable it is equal to the real build: level1, 1200
frames, identical hashes. At frame 1000 of level1 the pictures differ on frames
1001-1308 and are equal again from 1309, so a window started after 1309 from a clean
snapshot would pass. Through `tools/ref_pictures.py --plan`:

| plan entry | fault at | result |
|---|---|---|
| core: level1 held 3000 | 1000 | `FAIL: check-ref-pictures held level1 equal 2692 < 3000` |
| core: level1 held 3000 | none | `PASS: check-ref-pictures held=level1:3000/3000` |
| pin: user_round1_clear sound 10400 | 10300 | `FAIL: ... sound user_round1_clear equal 10301 < 10400` |
| pin: user_round1_clear sound 10400 | 10500 | `PASS` (after the pin's end: not seen) |

So a fault that acts before a window's start fails the suite through the from-power-on
core, and a pin fails on a defect inside its prefix.

### What snapshots would save
Today a window late in a movie costs its whole prefix (sampling window 30 of
user_round1_clear replays 18,600 frames). With snapshots (the snapshot worker's interface:
a window may start at any natural sync while the 68000 waits for vertical blank, normally
many instants per frame) each window costs its own 600 frames: the core can be chosen over
windows that start at a snapshot instead of prefixes, and
the sample can draw many more windows for the same frames.

## 9. A PASS line never comes from work that did not run

A PASS line never comes from work that did not run. The run of record and every landing's entry run start with no stamps and print the count of checks actually executed next to the count listed. In the developer's loop `unchanged=` is always printed. A seeded check is never stamped.

- `suites-record` clears `build/test-stamps` at its start and runs every suite with `FULL=1`,
  whatever `FULL` in the environment says. It counts checks actually run and checks listed as
  memberships (`executed=` and `listed=`, like `checks=`), prints `distinct=` for distinct check
  names, and FAILS when `executed != listed` or `unchanged != 0`. A check marked `random` is never
  stamped and is run even if a stamp file is planted for it; the seeded picture checks carry
  `seed=` in their PASS line and are never stamped or served from a stamp. The nine core parts do
  not use a seed and print none.
- Each suite line in the developer's loop prints `checks=<n> ran=<n> unchanged=<n> ...` even when
  `unchanged=0`. A check passes its suite only when its log has at least one line starting `PASS:`
  or `FAIL:` and the last such line starts `PASS:`; the name after `PASS:` need not equal the
  target name.
- `suites-record` judges every suite against 300 s fixed and prints `budget=300`; asking for
  another budget (`--budget`, `TEST_BUDGET`) fails the record after running its checks.
  `WHOLE_CORPUS` and `HAND_CORPUS` accept `1` or empty; any other value is an error, not
  `not_run`. `HAND_CORPUS=1` runs `check-hand-corpus` after the suites and prints
  `hand_corpus=PASS|FAIL`; `WHOLE_CORPUS=1` runs `check-ref-pictures-corpus` and prints
  `whole_corpus=PASS|FAIL`.
- The record is taken WARM: after `./dev build core-measure` and with the capture cache filled.
  Stamps are never used by the record. The 300 s budget means a warm run on a quiet machine; a
  cold checkout pays the build, core-measure and capture work inside the suites and is not the
  300 s figure. Reach the warm state with `./dev test-warm` (build, `core-measure`, and the
  whole-corpus replay that fills the capture cache; 667 s on this checkout with `core-measure`
  cached, started at load 11.68 with another worker's compiler running, so not a quiet-machine
  measurement). `suites-record` prints one `state:` line at its start saying whether the build is
  present, whether the core measurement is present, and how many capture-cache entries exist:
  `state: build=<present|absent> core_measure=<present|absent> capture_cache_entries=<n>`.
- Its final line has this shape:
  `PASS: suites-record suites=<n> checks=<n> distinct=<n> executed=<n> listed=<n> budget=300 over_300=none unchanged=0 whole_corpus=<PASS|not_run> hand_corpus=<PASS|not_run> total_s=<n> captures_made=<n>`
  and a failing record prints `FAIL: suites-record suites=<n> checks=<n> distinct=<n> executed=<n> listed=<n> budget=300 over_300=<list|none> failed=<list|none> unchanged=<n> whole_corpus=<PASS|FAIL|not_run> hand_corpus=<PASS|FAIL|not_run> total_s=<n> captures_made=<n>`.
- `./dev landing-record` is the manifest check for the same record: it forces `WHOLE_CORPUS=1 HAND_CORPUS=1`, runs the same code path and table, and prints the same final line with `landing-record` in place of `suites-record`: `PASS: landing-record suites=<n> checks=<n> distinct=<n> executed=<n> listed=<n> budget=300 over_300=none unchanged=0 whole_corpus=PASS hand_corpus=PASS total_s=<n> captures_made=<n>` (or the matching `FAIL: landing-record ...`).
