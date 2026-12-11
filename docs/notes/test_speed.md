# Test speed: runner, capture cache, time table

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

## 2. The reference-capture cache: `tools/capture_cache.py`

A reference capture is a pure function of the reference binary, the ROM, the movie and the
command line. `make_key(kind, files, args)` is the SHA-256 of a text naming each file's
SHA-256 and every argument, so an entry can never be stale: a changed byte of any input is
a different key and a miss. check-ref-pictures keys on `build/oracle/refemu`, the ROM, the
movie and the whole command line (`--movie <movie> --frames N --frame-every 1`).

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
the run (from `/proc/stat`) and an `adjusted` time: the wall time divided by
`(own + others' CPU) / (wall x cores)` when that exceeds 1. It can only excuse load that
was measured on the machine; on a quiet machine `adjusted = wall`.

## 4. Controls (`./dev check-test-infra`, about 20 s)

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
both caches verify; 14. (g) `run_jobs` order, failure naming, `SERIAL=1` equality.
