# Status

## 2026-12-18: the first hand-written functions with logic are in the decompiled build

Newest part; where the parts below disagree, this is newer.

- 2026-12-19, evening: 627 of 5,856 hand-written functions (21,638 of 321,038 code bytes) after round 6 (117 more, from batches dc24-dc26; 98 are one-instruction functions, most of them single steps of the decompressor at 004C3E-004CA6). `./dev check-hand-corpus`: `PASS: check-hand functions=627 executed=299 never_executed=328 readability_debt=0 traced=22/251110 picture_equal=173618/251110`. Held back: 01E94C and 057DB4 (rarest edge not reached at 20,000 states on every seed), 057D6A (flag N differs at 200,000 states). After this landing the owner paused the decompilation: `main` is the finished port (a8625a2 plus the rule 9 commit) and this work continues on `develop`.
- 2026-12-19, later: 510 of 5,856 hand-written functions (20,068 of 321,038 code bytes) after round 5 (36 more). `./dev check-hand-corpus`: `PASS: check-hand functions=510 executed=182 never_executed=328 readability_debt=0 traced=22/251110 picture_equal=169878/251110`. Held back: 25 functions whose rarest edge the corpus re-check at 20,000 states does not reach every time (accepted at 200,000; `local/single-thread/batches/held-20k-coverage.txt`); 00F98C, which writes the VDP through a port address its caller passes in a6, so the leaf verifier's hardware refusal never sees it (the corpus check caught it as a deferral violation); and 4 functions whose sanitizer build failed at 200,000 states.
- 2026-12-19: leaf verifier rounds 7 and 8. Derived ("neighbour") states are fresh random draws that keep only the bytes the edge's deciding branches read; coverage of an edge counts independent roots; R11 folds constants by C precedence and through casts; the mutant cases run in their own suite, `./dev test-decomp-verifier`. All 474 shipped functions still pass. Open (review 7, not a regression): R11 does not combine constants separated by another operand or brackets, e.g. `(x ^ 0x8000) ^ 0x7F`; folds ignore signedness.
- Evening of 2026-12-18: 474 of 5,856 hand-written functions (17,688 of 321,038 code bytes) after round 4 (85827b5); the leaf verifier gained caller-passed counter rules, divide-by-zero, divide timing helpers, bounded non-returning originals, infeasible-edge proofs and proven loop counts (739c669), and all 474 pass under them (`PASS: check-hand functions=474 ... picture_equal=173537/251110`). Held back: 26 functions whose rare edges the 20,000-state re-check reaches only by luck, until the verifier counts independent samples per edge (verifier-fixes round 7). test-decomp ran 298 s of its 300 s budget; it is to be split.
- Later the same day: 263 of 5,856 hand-written functions (37 stubs, 226 with logic; 5,234 of 321,038 code bytes), all accepted under the step-1 chain's verifier (R11/R12 number rules, hardware refusal). `./dev check-hand-corpus`: `PASS: check-hand functions=263 executed=95 never_executed=168 readability_debt=0 traced=22/251110 picture_equal=173993/251110`. The exact build's four binaries are still those of pass-0024. The counts of 65 below are from the first landing of the day.
- Hand-written functions in the decompiled build: 65 of 5,856 (was 2): 22 one-instruction stubs and 43 with logic. The exact build, what `./play` runs, is unchanged: its four binaries are byte for byte those of pass-0024.
- Their evidence. Each passed the leaf verifier with hidden seeds at 200,000 states. The decompiled build with all 65 equals the original code observed at the same sync points, record for record with time and in every frame column, on all 22 movies whole (251,110 frames): `./dev check-hand-corpus`, `PASS: check-hand functions=65 executed=33 never_executed=32 readability_debt=0 traced=22/251110 picture_equal=174734/251110`, 19 min 54 s. 32 of the 65 are entered by no movie; for those the leaf verifier is the only evidence.
- The decompiled build has its own timing, as decided under option C (`docs/DESIGN.md`, "Two builds"). Measured, not gated: it shows the exact build's picture on 174,734 of 251,110 frames. 12 movies keep the exact picture on every frame or on all but a few; the long play movies fall out of step with their recorded input from frame 7,639 (a refresh or an interrupt inside a hand-written function lands a few clocks away from where the exact build has it) and are a different playthrough from there. Per movie: the `decomp <movie>:` lines of `./dev check-hand-corpus`.
- What changed in the checks: `check-deferral-empty` is retired, and `check-hand` no longer gates on frame identity with the exact build, which no function longer than one instruction can meet; it gates on the rig comparison above (`tests/verify/check_hand.py`). `./dev check-hand` is the quick form (idle and level1 against the rig, a seeded 12,000-frame sample, a seeded sample of 8 functions through the leaf verifier), `./dev check-hand-corpus` the landing gate.
- How work is organised from this date: one coordinating thread does the build, the tools, the checks and the landings itself and hands out function writing in batches (`AGENTS.md`, "How work is organised"; `docs/briefs/decompile-batch.md`). A landing of hand-written functions rests on the byte-identity of the exact binaries plus `./dev check-hand-corpus` (`AGENTS.md` rule 17), not on a new whole-corpus run of the exact build.
- The leaf verifier reaches 1,425 functions (was 630): the step-1 chain and rung 1a landed on 2026-12-18, so a function may also end in a jump to another function entry, fall into the next one, or jump through a recovered jump table; each exit is a compared outside event. The reference-picture batch gate of that chain is removed: under option C the decompiled build is gated by check-hand, not by the exact build's pictures. Functions with calls, shared bodies and hardware access still need rungs 1b, 2 and 3 (`docs/notes/verifier_reach.md`).

State described: integration pass 0021p (test speed stages 0 and 1; the owner's data moved out of build/ into local/; the seven re-typed play-ahead movies; review 0014). The 0021o and older parts below are kept for history; where they disagree, this top part is newer. "Held" means the `--z80-held` test configuration, "sound" the game as played.

functions entered by the movies: 2037 of 5856
entered by the movies plus the 42 round-select probes (not in the corpus, not compared with the reference): 3183

## Counts and their sources

- Landings recorded: 6 (pass-0021q-0 with 2 commits, pass-0021q-1 with 2, pass-0021q-2 with 10, pass-0021q-3 with 8, pass-0022 with 8, pass-0023 with 8; 38 commits across the six moves); claimed 6, difference 0 (`local/landing-log.txt:1,5,10,16,28,37`; `local/deliveries/landing-time/TALLIES-SOURCES-1.md:9-20`).
- Landing attempts that stopped without moving main: 1 true stop found (pass-0022 first attempt, `local/deliveries/pass-0022/STOP-DIAGNOSIS.md:55-65`), against 3 reported, difference -2; the second reported candidate is the post-landing verifier failure in `local/deliveries/landing-gate/pass-0021q-0/STALE-PLAY.md`, and the third has no source on disk (`local/deliveries/landing-time/TALLIES-SOURCES-1.md:22-29`).
- Integrator mistakes that reached main: 0, against 0 reported, difference 0 (`local/deliveries/landing-time/TALLIES-SOURCES-1.md:31-37`).
- Worker-reported PASS lines contradicted by a re-run: 3, plus re-runs that passed with findings: 14; together 17 against 6 reported, difference +11 (`local/deliveries/landing-time/TALLIES-SOURCES-1.md:43-68`).
- Later versions of deliveries: 75 in 21 families against 29 send-backs reported, difference +46; the two count different things: every re-made version on disk after the earliest version of its family against send-backs ordered (`local/deliveries/landing-time/TALLIES-SOURCES-1.md:70-100`).
- Notes saying a brief was wrong: 21 against 41 reported, difference -20 (`local/deliveries/landing-time/TALLIES-SOURCES-1.md:102-130`).
- Cancelled tasks: 0 on disk against 2 reported, difference -2 (`local/deliveries/landing-time/TALLIES-SOURCES-1.md:132-137`).
- Provider errors ending a turn: 1 note (1 resume) found on disk against 5 reported, difference -4 (`local/deliveries/landing-time/TALLIES-SOURCES-1.md:139-150`; the five turns are in `local/ledger/events.txt:12-16` and the next line).
- On 2026-12-16 between about 20:56 and 21:53 UTC five worker turns ended on the model provider's error `server_error: Account authentication is unavailable`; each worker continued in its own thread from what was on disk, nothing was redone and no model or provider was changed. Sources: `local/ledger/events.txt:12-16` (five `provider-error` lines; their sources are `local/deliveries/combined-landing/remake-1/REMAKE-1.md`, `local/deliveries/combined-landing/COMMIT-ID-1-ACCEPT.md:7-17`, two `orchestrator report` lines and `local/deliveries/combined-landing/COMMIT-ID-2.md`); the grep for `resumed_after_provider_error` returns `local/deliveries/combined-landing/COMMIT-ID-1-ACCEPT.md` (line 157 carries `resumed_after_provider_error=yes steps_done_before=9 steps_run_now=5`) and `local/deliveries/landing-time/TALLIES-SOURCES-1.md` (line 146 records that line).
- From 2026-12-16 every such event is appended when it happens to `local/ledger/events.txt` (one line: time, kind, subject, source path), and this section is rewritten from that file at each documents pass; a count that is in no file is not reported.

## Bounded audio start-up (2026-12-15)

- Start-up stall, closed: when no sound server could be reached, the game sometimes waited for ever inside the sound library's device open (driver `alsa`, through the PipeWire plug-in), before it printed its first line. Caught stalls and starts of the hunt: 11 in 1,475; with audio off 0 in 300 (audio dummy 0 in 300; headless 0 in 300); by load (B5): 2 stalls in 85 starts below load 2, 4 in 196 at load 2 to 4, 1 in 919 above 4 (local/deliveries/play-timeline/PLAY-STUCK.md lines 152-212).
- The five earlier whole-check failures of check-play are of the "same timeline shape, cause inferred from eleven captured stalls"; they were not captured at thread level themselves (PLAY-STUCK.md lines 152-212).
- Cure: before its own audio start-up the game runs a copy of itself as a probe that tries the same start-up and answers within 3 s; no answer: the probe is killed, the game prints the `ristar: audio unavailable: ...` line with a reason that says the open did not return in time, and runs without sound for that session. Interleaved measurement: unpatched 9 stalls in 300, patched 8 time-outs in 300, none hung; the probe is not shown to hang more or less often than the game's own open did (9 of 300 against 8 of 300 in the same minutes). In the same measurement every unpatched start either printed its first line within 0.26 s or hung past the 30 s watchdog; none was merely slow. Added start-up time: about 6 to 9 ms; 3.2 s on a timed-out start (local/deliveries/audio-bounded/AUDIO-PROBE-1.md; AUDIO-PROBE-1-ACCEPT.md and REVIEW-AUDIO-PROBE-1.md).
- Loops (1,400 starts, 0 stalls; all other outcomes 0): author v1 300 starts, 0 stalls, 288 failed in time, 12 timed out after the driver started (local/deliveries/audio-bounded/AUDIO-PROBE-1.md M5); non-author v1 300 starts, 0 stalls, 287 failed in time, 13 timed out after the driver started (local/deliveries/audio-bounded/AUDIO-PROBE-1-ACCEPT.md R6); author on audio-probe-2 100 starts, 0 stalls, 96 failed in time, 4 timed out after the driver started (local/deliveries/audio-bounded/AUDIO-PROBE-2.md loop outcomes); non-author on audio-probe-2 300 starts, 0 stalls, 290 failed in time, 10 timed out after the driver started (local/deliveries/audio-bounded/AUDIO-PROBE-2-ACCEPT.md step 4); author on audio-probe-4 100 starts, 0 stalls, 97 failed in time, 3 timed out after the driver started (local/deliveries/audio-bounded/AUDIO-PROBE-4.md loop details); non-author on audio-probe-4 300 starts, 0 stalls, 296 failed in time, 4 timed out after the driver started, with /dev/snd empty as well (local/deliveries/audio-bounded/AUDIO-PROBE-4-ACCEPT.md step 4).
- Residue: When the sound server cannot be reached or does not answer, audio start-up gives up after at most 3 s; if the probe opened the device successfully, could not be started, or ended normally before saying it is the game's probe, the game's own open is not time-limited. Shown once by a planted blocking open: the game then hung until a watchdog (local/deliveries/audio-bounded/AUDIO-PROBE-1.md M6).
- Not measured: a start with a live sound server (PipeWire or PulseAudio). No measurement was made on the owner's desktop.
- To the owner: "On your desktop, sound should start as before; if a start ever prints `audio unavailable` with a time-out reason while your sound works elsewhere, tell us."
- To the owner: "The game now opens and closes the sound device once just before it opens it for real; if you hear a click at start that was not there before, tell us."
- A behaviour that changed only when audio fails: after a failure reported in time, the game process itself no longer makes the audio start-up calls (the line it prints is the same text as before, driver name included).
- Decided by the probe's identity line (local/deliveries/audio-bounded/AUDIO-PROBE-4.md; local/deliveries/audio-bounded/REVIEW-AUDIO-PROBE-4.md section B):
  - the probe's first act is one line that says it is the game's probe, written before any call into the sound library;
  - identity seen and no answer (any exit status, a signal, or not reaped): the game prints the reason `the audio probe ended without an answer` and runs video only;
  - identity not seen and the child exited normally: what ran was not the game's probe (a start through the dynamic loader, another program image), and the game opens sound as before, with no time limit;
  - identity not seen and the child was killed or could not be reaped: the no-answer line;
  - at the deadline the probe is killed and the time-out line is printed.
- Named remaining case: the game's own probe can still end normally before its identity line in two ways, both before `main`: the dynamic loader exits when a library has gone since the game started, and the SDL2 compatibility library's load-time code ends the process when it cannot open SDL3. Both need a file to vanish or memory to run out after a successful start; the result is the behaviour from before the probe existed. Named, not fixed (local/deliveries/audio-bounded/REVIEW-AUDIO-PROBE-4.md section C).
- The tried-and-dropped exit-status rule: statuses cannot separate the cases, because a start through the dynamic loader makes the child exit with status 1 without writing anything on descriptor 3 (local/deliveries/audio-bounded/AUDIO-PROBE-3.md).
- Check cases W7-W13 (local/deliveries/audio-bounded/AUDIO-PROBE-2.md; local/deliveries/audio-bounded/AUDIO-PROBE-4.md):
  - W7 plants a `delay_read` wrap that holds the parent after `fork` until a gate (and stops/continues the game during the probe wait); it requires the game to read the complete `ok` answer already in the pipe at the deadline, print no `audio unavailable` line, make its exact startup calls and submit sound, and leave no probe.
  - W8 plants an `exec_other` wrap that execs the game with `--w8-unknown-option` instead of the probe (exit status 2, no answer); it requires `event=exec_other`, no `audio unavailable` line, no non-game audio calls, and the game's own startup calls and sound.
  - W9 plants an `exec_fail` wrap whose `execv` returns `ENOENT` (child writes `noexec`); it requires `event=exec_fail`, no `audio unavailable` line, and the game's own startup calls and sound.
  - W10 plants `probe_kill`: the wrapped `SDL_InitSubSystem` in the probe kills it with `SIGKILL` before the real init; it requires exactly one unavailable line equal to the no-answer line, zero game audio calls, and no probe 1 s after the line.
  - W11 plants `probe_exit0`: the wrapped `SDL_InitSubSystem` in the probe calls `exit(0)` before the real init; it requires the no-answer line, zero game audio calls, the probe in the call log, exit 0, 5 frames, and no probe 1 s after the line.
  - W12 is W11 with `probe_exit1` (`exit(1)`): the same requirements, so classification does not depend on exit status.
  - W13 plants `exec_false`: wrapped `execv` runs the actual `false` executable found on PATH (validated executable, argv[0] its path, exits 1, writes nothing); it requires `event=exec_false`, no `audio unavailable` line, no non-game audio calls, and the game's own startup calls, sound, frames and exit 0.

### The owner's session of 2026-12-15

The owner reports playing with `./play` from the start "until 2-2", and says "everything looks great". From the coordinator's reading of the session files: session `local/sessions/20261215-195538-2056187.movie`, 90,273 frames (about 25 minutes), exit line "window closed" (no crash, no trap); audio log: 0 audio refills; 59 frames over the frame budget, the longest 26.46 ms at frame 707; mean frame work 6.21 ms. The earlier owner reports (a crash after level 1; audio stutter; pad A pausing) did not recur in this session; that is confirmed by the owner only in general ("everything looks great"), not item by item.

- The session is now the movie `movies/long/owner_round2_20261215.txt`; it replays headless to the end: 90,273 frames, exit code 0, 278.664 s with `--state-every 1` (266.137 s hashes only in the sound configuration, 258.404 s in the held configuration) (local/deliveries/owner-session/OWNER-SESSION-1.md sections 2 and 5).
- The replay route: ROUND 1-1 begins at frame 2,152; the bonus scene runs from frame 17,545 to 18,823 (back to scene 00 at 18,824); ROUND 1-2 at 23,404; ROUND 1 BOSS at 34,000; ROUND 2-1 at 39,162; ROUND 2-2 at 53,383; ROUND 2 BOSS at 81,894; ROUND 3-1 start at 90,208; last frame 90,272 (local/deliveries/owner-session/OWNER-SESSION-1.md section 2). The owner's own words were "until 2-2"; both facts are recorded here and not reconciled.
- Sound configuration: equal to the reference emulator on 90,273 of 90,273 frames; `tests/ref_pictures/floors_long_sound.txt` records the sound-only floor 90273/90273/90273 (local/deliveries/owner-session/OWNER-SESSION-1.md section 3).
- It runs as `check-movies-long-floor` in `soak`, sound configuration only, and has no held floor. Until this landing no landing replayed any long movie: `check-movies-long` ran only in `./dev soak`, which neither `./dev test` nor `suites-record` runs (`tools/test_suite.py:330` leaves `soak` out of `suites-record`, and `tools/test_suite.py:497` leaves it out of `test`). The gate itself has run no whole-corpus or hand-corpus target so far: its six manifests recorded only check-landing-gate, check-landing-gate-rom, check-play, check-rom-scan-tree, check-local-kept, check-build-id, check-game-sound-control, check-vdp-render, check-vdp-render-control, check-sdl-audio-split, web-check, check-line-redraw, check-platform-vdp-io, check-platform-render, check-movies, check-ref-pictures, test and check-play-timeline-control (`local/landing-log.txt:1-39`). None of the six manifests recorded check-ref-pictures-corpus or check-hand-corpus, and `./dev test` leaves check-ref-pictures-corpus out (a soak-only row, `tests/infra/checks.txt:111`). The owner's movie `movies/long/owner_round2_20261215.txt` has a reference-picture floor for the sound configuration only, 90,273 of 90,273 frames equal (`tests/ref_pictures/floors_long_sound.txt`), checked by `check-movies-long-floor` in about 440 s; its held configuration is parked (it differs from the reference from frame 17,296) and has no floor. Both long-movie checks stay in `soak`, outside the 300 s budget of the timed suites, and the manifest of every FULL landing names `check-movies-long` and `check-movies-long-floor` as checks of their own, starting with this landing; hand and documents landings do not run them, and the movie is never trimmed.
- Coverage: the 22 corpus movies enter 2,037 of 5,856 functions; with this movie they enter 2,393 (this movie alone 2,086, 356 newly entered). It enters 42 of the 63 accepted-and-waiting hand bodies (corpus 40; union 44) and 4 of the 23 recorded as entered by no movie: 011E42, 011E46, 011E4E, 02B758 (0 of the 23 before). Measured costs: full headless replay 266.137 s sound and 258.404 s held; reference replay 241.218 s; picture comparison 0.373 s sound and 616.550 s held (both 616.923 s) (local/deliveries/owner-session/OWNER-SESSION-1.md sections 4 and 5).

## The owner's decision of 2026-12-10: two builds

The owner, verbatim: "okay. option C". Two builds from one source tree (docs/DESIGN.md, "Two builds"):
- The EXACT build is the static translation: what `./play` runs and what is compared with the reference emulator: with the platform row-recolour patch it is identical to the reference emulator on every frame of all 22 default movies in the sound configuration, 251,110 of 251,110 frames; `play_round2_1` is 36,400 of 36,400 (was 33,163), and the earlier picture difference from frame 25,672 was caused by a colour write within the first 860 mclk of an active line recolouring the row already drawn (docs/hw/platform_spec.md section 11), not by the timing of mid-frame VSRAM writes (that earlier suspect was wrong), measured by `./dev check-ref-pictures`. The held configuration still differs from the reference on some frames; it is a test option, not what players run. It is the proof of fidelity and stays pure translation. The checks that compare against the reference emulator (check-ref-pictures, check-game-sound, the timing vectors) are the independent evidence of fidelity; check-movies, check-hand and check-timing-lead-rig compare against the rig, which shares src/platform and the project's timing rules. The two accepted one-instruction hand-written functions (fn_0044AE, fn_0C8DC0) are linked into the decompiled build only, and the checks `check-decomp-build`, `check-exact-pure`, `check-play-exact` and `check-web-exact` guard that the exact build and the browser bundle have no hand-written code (docs/notes/side_build.md).
- The DECOMPILED build (`build/ristar-decomp`) is intended to become the program made of hand-written C with its own timing; on the current tree it is the translation plus the accepted hand-written functions (`./dev worklist-summary`). Its standard: per-function equivalence for every function in it; equality with the original code at the same sync points on every movie (`./dev check-hand-corpus`); every movie reaches its end with no trap; picture agreement with the exact build measured and reported per movie (a measurement, not a gate).
- The quiet-call contract (hand-written functions kept frame-exact as a shadow) is shelved, not built; its note (docs/notes/stage2_exact_timing.md, review 0013) stays as a recorded option.
- Switching `./play` to the decompiled build is the owner's decision, later, on evidence.
- Decompiled build: built by `./dev decomp` (side-build T1/T2; `docs/notes/side_build.md`); the earlier steps 1, 2, 5a, 5a2, 7, 6a and R16 (review 0016, below) and their shadow comparison are superseded.

## Now running / Next / Blocked

No check is known to fail on main. `./dev check-local-kept` has passed on main since pass-0021q-2; the landing's own check line was `PASS: check-local-kept cases=5 targets=clean,clean-cache planted=7 build_work=kept files_copied=1090 control_reported=15/15 seconds=3.5`. The owner's data under `local/` and `rom/` was verified by checksum before and after both landings of 2026-12-14 (149 and 158 files; none changed, none missing). At pass-0021q-2 the check caught 2 of the reviewer's 12 further attempts and six holes were open (N2, N7, N8, N9, N10, N12 in `local/deliveries/landing-gate/REVIEW-0020-RECHECK3.md`); `gate-s6s8.patch`, in this pass, closes them with controls that fail first (`local/deliveries/landing-gate/REVIEW-0020-S6S8.md`: ACCEPT, 7 of 7 closed, the reviewer's own six attempts caught, nothing weakened; the check then prints `control_reported=20/20` and the three gate self-tests `cases=112`, `cases=80`, `cases=14`). Every manifest runs check-local-kept, and the whole `./dev test` is run on the assembled tree before every pass until the fast suites land; after they land, every landing's manifest runs every suite. check-local-kept failed on main from pass-0021q-0 to pass-0021q-2 because the manifests of pass-0021q-0 and pass-0021q-1 ran the gate's self-tests and check-play, not this check and not the whole suite.

Landed on 2026-12-14 through the landing gate: pass-0021q-0 (27b9525 to 6c6b300), the gate itself (`tools/landing_gate.py`, `tools/landing_rules/rom_data.py`, their self-tests), by the gate's bootstrap, which is refused from now on because the gate files exist; pass-0021q-1 (6c6b300 to d1b51dd), the whole-tree ROM-data scan (`./dev rom-scan-tree`) and the removal of 576 ROM-derived bytes from `logs/0021c-batch.log`; pass-0021q-2 (`d1b51dd014031b08340bd90ae30415e5ef6099b6` to `54cc1cf31ecd80b241208b539a962b4d148b7e90`), 10 commits, whose `PASS: land` line was `PASS: land pass=pass-0021q-2 main=d1b51dd01403->54cc1cf31ecd commits=10 checks=5 manifest_sha256=86f17f30ff116d1306803a176300da27c652f0b904fdaa107f3ec7b8bd67aaa1 bootstrap=no`. Whole-tree scan of record at d1b51dd, real ROM, private cache: `PASS: rom-scan-tree rev=d1b51dd01403 files=1091 cached=137 findings=0 known=1 seconds=218.59`. Each landing was re-checked by an agent that did not land it: the tree recomputed from the base and the patches without the gate equals main's tree, and the gate files equal the reviewed hashes. Soak was not run: the command is not on main before the fast suites.

For pass-0021q-2 the entry run was the whole `./dev test` on tree `9cd12ebb2c5c7ec50f7e9de9f28be9d8e3e92b34`: `PASS: test 43 checks`, 3324 s on a loaded machine (load 12.8 at the start, 2.2 at the end; not a quiet-machine figure). The gate hash on main after it is `f2275c9a0107b359d4c3fec121fb4fa143111bd7932091b4023fcd220793a626`. The independent verifier found history, tree, gate files, the five checks re-run and the scan all the same; one difference was reported, printed as `FAIL: verify-0021q-2 differences=V4`: two files under `local/deliveries/verifier-step1/` no longer matched the integrator's checksum list, because a worker had overwritten its own partial delivery with the complete one after the landing; the integrator's own comparison at landing time was clean. The V4 difference is settled: the two files' modification times are 04:12:50 and 04:14:12 UTC, three and four minutes after the landing record (04:09:56 UTC), and `fix-a.patch` on disk has the sha256 its note names (`368c3ed5...`), so it was a later delivery, not damage, and not a difference in the landing. A delivery is never overwritten; every version gets its own file name. The scan of record for that commit is `PASS: rom-scan-tree rev=54cc1cf31ecd files=1091 cached=137 findings=0 known=1 seconds=203.16`; `cached=137` on a cache that was empty before the run is true and expected, because main tracks 1,091 files with 954 distinct contents, so 137 files repeat a content already scanned in the same run. Files: `local/deliveries/landing-gate/pass-0021q-2/` (`ENTRY-RUN.md`, `VERIFY.md`, `manifest.txt`). The independent verifier runs again at pass-0021q-3 and at the speed-2 landing, then at every third pass.

How a pass lands now: the patches and a manifest (base, patch hashes, harness paths, checks with their exact expected last lines) are written beforehand; a worker makes sure the patches apply and their checks pass on the assembled tree; an integrator runs a fixed command list and decides nothing; `tools/landing_gate.py land` moves main by fast-forward only when every rule passes; another agent re-checks the result. A rehearsal on a throwaway clone showed the gate on main refusing a pass with an undeclared harness change (`landing-gate: G8 harness changed without a harness line: mk/rom_scan.mk`, `FAIL: land L3 main_moved=no gate failed`); the clone's main did not move.

Checks whose result depends on machine load (known): the named timing probe `probe-sdl-audio-timing`, and check-play, whose cases time out when another agent runs check-play at the same time (seen twice on 2026-12-14: cases g_retry_next and b_x11, exit status 124; alone it passes). Until the slot scheduler of the fast suites is on main, no two agents run check-play at once. Its time-outs are not raised. Until this pass, the build stamp's make rule depended on a wildcard over `.git/refs/heads/*`, so a new branch under a refs directory in any worktree made the header stale and main's play binary read as out of date (check-play's up-to-date check asked for a rebuild); in a linked worktree the wildcard matched nothing, so commits never refreshed it. The build identity is now the side file `build/build-id.txt` beside the binaries, written at make parse time from `git rev-parse --short HEAD` and replaced only when its content differs; it is an input of no compile or link rule. The database edge count is a compile definition refreshed when `db/indirect.txt` changes; `check-build-id` tests the side file and report in 5 cases: of the 23 old assertions 11 are kept, 10 put back and 2 replaced by their inverse (after a commit nothing is rebuilt) (`PASS: check-build-id cases=5 side_file=build/build-id.txt relinked_after_commit=0 report_equals_side_file=yes worktree_fault=caught`). Test-speed Part C: `decomp` (9 checks, cold prerequisites) took 257 s and `repro` (check-reproducible-build 236 s and check-reproducible-build-control 0 s) took 237 s, both under 300 s; `exact-smoke-round2-held` was split by frame range into `0-29000` (166 s) and `29000-35400` (195 s) with equal floors 23409+2=23411 and within floors 23620+24=23644; the owner movie's sound-only floor is 90273/90273/90273 (no held floor; both long-movie checks stay in soak, and every FULL landing's manifest names them).

In the entry run of pass 0024 the suite `play-input` took 295.2 s of its 300 s, because its two exclusive checks ran one after the other (`check-play-timeline-control`, 278 s with two planted stalls that each wait 55 s on purpose, then `check-sdl-input`, about 16 s); `check-play-timeline-control` is now split by planted case into `check-play-timeline-control-dev-shell` in `play-input` and `check-play-timeline-control-game-start` in the new suite `play-timeline`, and the whole check runs in `soak` only (docs/notes/test_speed.md, "Splits and display locks in B3").

- Updated from the stock-take of 2026-12-14 at about 14:15 MST (local/deliveries/STOCKTAKE-2026-12-14.md; main was c8232be, pass 0021p, then; pass 0021p's landing was completed the same day). Work stopped from about 23:50 MST on 2026-12-10 to about 14:00 MST on 2026-12-14 because the account's usage limit was reached. The stock-take read files only: no build, no check, no git write.

### Now running

- Only two agents run at a time since the weekly limit. At the time of the stock-take the integrator was finishing pass 0021p and an agent was running in the test-speed worker's worktree; what that agent is doing is not stated in any file. The stock-take agent was the third and only read files.
- No worker delivery has been landed since 0021p. Everything below is delivered and waiting in local/deliveries/.

### Next

- The first acceptance pass of the side build does not start until both worker briefs (`docs/briefs/decompile-cluster.md`, `docs/briefs/decompile-one-function.md`) name `build/gen-decomp` for `orig_` bodies and that correction has landed.
- Landing order recommended by the stock-take, each step after the one before it:
  1. The leaf verifier's step 1 (local/deliveries/verifier-step1/, the patch rebased on e97321a, 27 files). It applies clean on c8232be. It needs the second re-check of the rebased patch first (review 0012 and its first re-check closed the must-fix; one new should-fix, R1, is open). The decompiled build's liveness-dependent steps are superseded by the side build.
  2. Superseded by the side build (`docs/notes/side_build.md`): the decompiled build's steps 1, 2, 5a, 5a2, 7, 6a and R16 (local/deliveries/decomp-side-build/), without step-R16-wiring.patch. All seven apply clean in that order on c8232be. Review 0016 and its re-check say ADOPT WITH CHANGES: the two must-fix findings and nine should-fix findings are resolved by step-R16; five new findings (N1 to N5) are open.
  3. Test speed stages 2 to 4 (speed-2, 29 files), after review 0018 and rebased once on top of the two above. It rejects one hunk on c8232be (mk/test.mk, which it rewrites whole; check-local-kept, landed in pass 0021p, is missing from its tests/infra/checks.txt), and one more hunk in mk/verify_leaf.mk against the verifier's patch. It also takes the decomp wiring as checks.txt lines: the TEST_CHECKS line that step-R16-wiring edits does not exist after speed-2, and both define a target test-decomp.
  4. Snapshots (local/deliveries/snapshots/), last, after the four must-fix findings of review 0017 are fixed. It applies clean on c8232be; after the decomp stack it applies with one fuzz hunk in src/platform/m68k_rt.c.
- Test speed stages 0 and 1 and the owner's data in local/ are already landed (pass 0021p). speed-2's own result is `FAIL budget`: the full test took 434 s against the 300 s budget on a loaded machine (load 6 to 14), where about 310 s is its estimate of a quiet run; the author asks for a judgement on a quiet machine.
- Of the five combinations of waiting patches, only the verifier alone applies clean; the others need the hand merges named above.

### Blocked

- Resolved: `play_round2_1` in the sound configuration was identical to the reference on 33,163 of 36,400 frames, with the picture differing on 3,237 frames from frame 25,672 (worst 132 px) and VSRAM on 1,423, while RAM, VRAM, CRAM and registers were equal on every frame. The earlier suspect (the timing of mid-frame VSRAM writes) was wrong; the cause was a colour write within the first 860 mclk of an active line recolouring the row already drawn (docs/hw/platform_spec.md section 11), and the platform row-recolour patch makes all 22 sound movies equal on every frame, 251,110 of 251,110, and `play_round2_1` 36,400 of 36,400 (measured by `./dev check-ref-pictures`).
- `./dev test` must say in words when the web checks are not run.
- The leaf verifier: the chain is `step1-on-e97321a`, `r11`, `seed`, `join`, then `fix-a`, all under `local/deliveries/verifier-step1/`, not landed. The second review (`local/deliveries/verifier-step1/REVIEW-0012-RECHECK.md`) said NOT_READY with two must-fixes. Fix A answers both: a number inside the timing call is refused by a new rule R12, and acceptance refuses a staged file whose bytes differ from the verified ones, so the reviewer's tamper script now ends in a refusal. Worker-reported line after fix A: `PASS: check-verify-leaf accepted=11 (equal on sampled states, not proven equal) readability_debt=5 mutants_rejected=90/90 open_attacks=1 seed_fixtures_found=3/4 open_seed=o7e-even-address`. Still to come: fix B (computed constants linted and seeded, pair sampling from the run's seed, single acceptance at 200,000 states), fix C (the liveness scan reads every copy and the whole call block), then one limited re-check. The computed-value rule of fix B carries two written definitions for honest shapes, a sum of cycle costs assigned to a clock accumulator and the 8-bit or 16-bit negation of an allowed number, each with controls that must be refused; no fixture body was edited for them. Bulk weak-tier submission stays blocked until that re-check. A PASS of the verifier means equal on the states tried, not proven equal; two more nets stand behind it: the decompiled build is compared with the exact build over the movies, and the decompiled build never replaces `./play` without the owner's word. After A, B, C and the one re-check, further deliberately hidden triggers go on an open-attack list whose count is printed, and get no task.
- Test speed: the fixes to review 0018 are delivered and joined into one patch, `local/deliveries/test-speed/speed-2c-join.patch`, written on the tree of this pass, not landed; the fixed core is 16 segments, 200,300 frames (160,900 held, 39,400 sound) and must be split by movie group to fit 300 s per suite; 14 items are open (`local/deliveries/test-speed/SPEED-2C-JOIN.md`); the quiet-machine run of record and the per-suite table against the 300 s budget are owed. The web check's inputs are fixed by `web-1`, in this pass: analyze writes its outputs only on change and the web link rules depend on `build/gen/used_ops.txt`; `PASS: web-check idle600=equal level1_1400=equal fps=60.0`.
- The decompiled build: the side build (side-build T1/T2, `docs/notes/side_build.md`) is in the tree; the earlier delivery's N1-N5, its `src/game/decomp/functions.txt` plan and its remaining steps 2b, 3, 4, 5b, the rest of 6 and 8 and the liveness mask are superseded.
- Snapshots: must-fix MF1 (a reference-certified snapshot is checked on the picture only and handed to every later build), MF2 (certificate laundering), MF3 (the design note lists a whole routine: hard rule 1, to be described in words instead) and MF4 (the completeness audit sees names, not fields); should-fix SF1 to SF6 are open too (cost 358 s against the 300 s budget, the PASS line says more than ran, the save and load code ships in the play binary, INTERFACE.md should be committed as docs/notes/snapshots_interface.md). There is no fix delivery.
- The history was rewritten on 2026-12-18, the owner's decision, before the first push to the private repository `carterworks/wristfeel`: the 60 commits up to 044e741 (licence wall round 2), which held platform code transcribed from the reference emulator, are squashed into one root commit with 044e741's tree, and `logs/0021c-batch.log` holds its cleaned content (from d1b51dd) in every later commit, so the 576 ROM-derived bytes of 82f1640 are in no commit. Every commit of the new history passes `rom_scan_tree.py` with findings=0. Commit hashes cited before this date refer to the original history, kept privately as a bundle under `local/`.

### Open items already ruled on

- Resolved in this pass: check-sdl-audio is split into a load-independent check and a named timing probe. `PASS: check-sdl-audio-split cases=10`; the load-independent check prints `PASS: check-sdl-audio no_audio=video-only no_video=explained frames=3600 submitted=2883714 expected=2883714 bad_sizes=0 timing=not-checked-here(see probe-sdl-audio-timing)`; the named timing probe is `probe-sdl-audio-timing`.
- ./dev test must say in words when test-web is not run. speed-2's `test` leaves test-web out; the summary of a run must name that.
- Round 2-1, sound configuration, movie play_round2_1: the picture differed from the reference emulator in the vertical scroll on 3,237 frames from frame 25,672 (33,163 of 36,400 frames identical; RAM, VRAM, CRAM and the VDP registers equal on every frame; VSRAM differs on 1,423). The suspect named in pass 0021p, the timing of mid-frame VSRAM writes in the platform's VDP, was wrong; the cause was a colour write within the first 860 mclk of an active line recolouring the row already drawn (docs/hw/platform_spec.md section 11), fixed by the platform row-recolour patch. Its sound floor is now 36400/36400.

### Other open facts

- Candidates: four untracked directories in MAIN, candidates/fn_00460A, fn_004A6C, fn_0053FC and fn_006474 (4 files each, each with a REJECTED.txt), are not tracked; whether to commit or remove them is not decided in any file.
- Worktrees: 19 exist, every HEAD is an ancestor of main, 15 hold uncommitted changes (list in the stock-take); the unlanded work of the four waiting deliveries sits in t3-f1d4ce7a (test-speed), t3-1fe878e2 (decompiled build), t3-e43fc5af (verifier) and t3-cbb2fa96 and t3-cbe36d42 (snapshots).
- POLICY (since 0021m): any indirect edge or entry found by any worker reaches the integrator in the same pass cycle as a database-only change.

### Seen, no task

Gate work has stopped by decision after S6-S8. Text scans do not converge against deliberate dodges; the defence against deliberate reshaping is AGENTS rule 16 plus a reviewer reading every change to a check or harness file. A new hole that somebody sees goes on this list and gets no task. No further gate or scan pass unless a real landing goes wrong or the owner's side asks.

- `./dev oracle` reported the reference binary up to date although it was stale against the current flags and still held a checkout path (`local/deliveries/test-speed/SPEED-3.md` lines 35-38 and 54-55); not fixed here.
- An exception-handler alias of the helper's name is not reported.
- A pattern-match capture of the helper's name is not reported.
- A plain import of the helper's name is not reported (only an aliased import is).
- Assigning the helper's name through the globals mapping is not reported (a text-scan limit).
- The helper uses module-level path and source-file names; rebinding those would change it without changing its pinned hash (read, not tested).
- The line-prefix stripper is quadratic: it copies the line once per prefix it removes; one combined expression would make it linear.
- Two product-name forms the name rules are meant to refuse still pass both name rules (pre-existing).
- Paste forms still missed, 0 of 400 each: grep context lines, a git grep revision prefix, a path containing a space, and a trailing comment on every line.
- The check's allowance was wider than the helper's call sites; the earlier STATUS claim about it was untrue and is corrected above.
- An agent shell had one GIT variable set and both rehearsal landings passed anyway; the integrator's shell must still print 0 for the GIT-variable check.
- The line-based scan only flags a line that holds both a local mention and a write verb; a path built on one line and written on another is not seen, and this remains a blind spot for the whole repository (`local/deliveries/landing-gate/REVIEW-0020-RECHECK2.md` section 9.4).
- 12 of the 76 compile rules under `mk/` and `oracle/` have no header prerequisites: `mk/game_sound.mk:6`, `mk/play.mk:4`, `oracle/dasm_tool.mk:3`, `oracle/m68k.mk:18`, `oracle/m68k.mk:45`, `oracle/m68k.mk:49`, `oracle/m68k.mk:56`, `oracle/oracle.mk:32`, `oracle/timing.mk:16`, `oracle/timing.mk:22`, `oracle/z80difftest.mk:37`, `oracle/z80difftest.mk:41` (RERUN-3 table).
- A restored snapshot state must leave no row counting as drawn, or the first colour write after a restore could recolour a row from stale data.
- For a write on line 224 `check-line-redraw` pins the two conditions only together.
- Make variables: the three `AUDIO_BOUNDED_WRAP_BIN`, `AUDIO_BOUNDED_SCRIPT_BIN` and `AUDIO_BOUNDED_GAME_BIN` variables were removed in `audio-probe-2`; `AUDIO_BOUNDED_WRAP` and `AUDIO_BOUNDED_SCRIPT` are `override`, but ordinary make variables (`BUILD`, `ROM`, `SDL_BIN`, `AUDIO_BOUNDED_DIR`) can still be set on the command line, as for every check (local/deliveries/audio-bounded/AUDIO-PROBE-2.md section 1). Remedy decided project-wide, owner the landing gate and the suite runner: every check is started with no command-line variable overrides and a fixed environment, and the record of a run names the path and sha256 of each binary it ran; it comes with the binary-hash skipping plan (local/deliveries/audio-bounded/REVIEW-AUDIO-PROBE-2.md section D).
- The check reads the 3 s deadline from the source tree (`src/platform/backend_sdl.c`), not from the binary it runs (local/deliveries/audio-bounded/AUDIO-PROBE-2.md "Not changed, on purpose"; AUDIO-PROBE-4.md change 5).
- The check's `never_expected` count is taken from the same list it counts (local/deliveries/audio-bounded/AUDIO-PROBE-2.md section 5).
- W7's stop-and-continue signal adds nothing to what its delayed read already shows (the wrapper holds the parent after `fork` until its gate, so the complete answer is already in the pipe when the deadline read runs); the earlier SIGSTOP-during-probe-wait bullet from the first patch is replaced by this one (local/deliveries/audio-bounded/AUDIO-PROBE-4.md "Not changed, on purpose"; AUDIO-PROBE-2.md W7).
- A `poll` or `read` error other than `EINTR` ends the wait without draining the pipe, so an identity line still in it could be missed (local/deliveries/audio-bounded/REVIEW-AUDIO-PROBE-4.md finding 2).
- The probe's line writer (`probe_write_line`) does not retry a short or interrupted write; a failed identity write exits 127 and failed answer writes leave identity seen with no answer (local/deliveries/audio-bounded/AUDIO-PROBE-4.md change 3; AUDIO-PROBE-4-ACCEPT.md finding 2).
- `fork` runs other libraries' fork handlers in the child before the probe is executed; at worst that gives a false time-out, never a hang of the game (local/deliveries/audio-bounded/REVIEW-AUDIO-PROBE-4.md finding 3; REVIEW-AUDIO-PROBE-1.md finding 4).
- The error text of a failed probe is cut at its first newline and at 300 bytes, so a very long or multi-line sound-library error is shortened in the printed line (local/deliveries/audio-bounded/REVIEW-AUDIO-PROBE-4.md finding 3; REVIEW-AUDIO-PROBE-1.md finding 6).
- The check's time bounds depend on machine load (deadline+1500 ms and the 1 s probe-gone check) (local/deliveries/audio-bounded/REVIEW-AUDIO-PROBE-4.md finding 3; AUDIO-PROBE-4.md "Not changed, on purpose").
- In the test setting without a sound server, 10 of 300, 3 of 100 and 4 of 300 starts reached the 3 s deadline after the driver started (local/deliveries/audio-bounded/AUDIO-PROBE-2-ACCEPT.md step 4; AUDIO-PROBE-4.md loop details; AUDIO-PROBE-4-ACCEPT.md step 4).
- Held differences: the owner movie `movies/long/owner_round2_20261215.txt` has no held floor (its sound-only floor is 90273/90273/90273 in `tests/ref_pictures/floors_long_sound.txt`); in the held configuration its first difference from the reference is at frame 17,296 (the game leads), rows 152-180, picture `local/deliveries/owner-session/diff_017296.png`; this is the list of held differences, no task (local/deliveries/owner-session/OWNER-SESSION-1.md section 3).
- 23 other wall-clock bounds of the same kind as the display-lock control remain in the controls and check helpers (`local/deliveries/test-speed/DISPLAY-LOCK-CONTROL-1.md` section 5); they are listed, not changed.
- `check-hand`'s cold cost after a change of the exact trace binary or of the coverage planner was 4,681 s in one `./dev check-hand` run on a loaded machine (44 instruction-dump trace runs, 22 movies in 2 configurations; `local/deliveries/side-build/T2-CHECK-HAND-TIME-1.md:3-16`); the shared coverage measurement is also a prerequisite of `./dev test-warm`, whose cold run in T2 acceptance was 5,076 s (about 4,510 s coverage measurement plus 564 s `check-ref-pictures-corpus`), after a quiet wait; the whole `check-hand` cost has not been re-run cold on a quiet machine (`local/deliveries/side-build/SIDE-BUILD-T2-1-ACCEPT.md:119-150`).
- `./dev check-sdl-input` prints `PASS: sdl-input frames=1400 controller_cases=67`, without `check-` in the name; the script `tests/sdl/check.sh:117` prints `PASS: sdl-input frames=$frames controller_cases=$controller_cases` (`local/deliveries/landing-gate/pass-0023/VERIFY-READING.md:6`).
- `./dev check-audio-bounded` prints no longest measured start-up time in its PASS line, although the documents speak of a bound; its line is `PASS: check-audio-bounded deadline_ms=3000 never_exits=12/12 late=ok in_time=ok fail_in_time=ok refused=ok w7=ok w8=ok w9=ok w10=ok w11=ok w12=ok w13=ok plant=p0,p1,p2,p3,p4,p5 exit_worst_ms=133` (`local/deliveries/combined-landing/remake-1/REMAKE-1.md:73`, `local/deliveries/landing-gate/pass-0023/VERIFY-READING.md:8`, `tests/audio_bounded/check_audio_bounded.sh:1042`). It prints `deadline_ms=3000` (the deadline) and `exit_worst_ms=133` (the worst exit latency), not the longest measured audio start-up time.
- `tests/infra/compare_builds.sh` is run by no make target and has no row in `tests/infra/checks.txt`: it is reachable only by hand (search of `mk/`, `Makefile`, `dev` and `tests/infra/checks.txt` prints nothing; `local/deliveries/combined-landing/COMMIT-ID-2-ACCEPT.md:102,118`).
- `check-reproducible-build` counts object files left in the build tree by older builds: `objects_scanned=141` against 137 in a clean tree, because four stale exact hand objects remain in this checkout's `build/game-obj*` (`local/deliveries/combined-landing/COMMIT-ID-1-ACCEPT.md:41,47,148`; `local/deliveries/combined-landing/COMMIT-ID-2-ACCEPT.md:27,31,124`).
- `check-ref-pictures-corpus` prints a last line beginning `PASS: check-ref-pictures`, not its own target name, because `tools/ref_pictures.py:549-550,560` defaults the label to `check-ref-pictures` and `mk/ref_pictures.mk:88-100` passes no `--label` (`local/deliveries/test-speed/SPEED-3D.md:128,130-131`).
- `check-movies-long` has no stored seconds in `tests/infra/test_times.txt` (`tests/infra/test_times.txt:85` has only `check-movies-long-floor`; `local/deliveries/pass-0024/LANDING-0024-FACTS.md:222`).
- The gate has no way to check a manifest's lines without landing: `./dev -- python3 tools/landing_gate.py --help` offers only `--repo`, `--base`, `--tip`, `--manifest`, `--manifest-sha256` and `--bootstrap` (`local/deliveries/test-speed/SPEED-3D.md:89-92`).
- The gate does not clear stamps, so a manifest check that is a plain suite target uses stamps; only the record targets clear them: the gate runs checks in the worktree without clearing stamps (`tools/landing_gate.py:456-474,591-599,818-833`), `tools/test_suite.py:200-216` serves a matching stamp, while `tools/test_suite.py:336` removes `build/test-stamps` and `:367` sets `FULL=1` for the record suites (`local/deliveries/pass-0024/LANDING-0024-FACTS.md:39`).

#### PASS 0021p: RESULTS ON THE CURRENT BUILD

- The owner's instruction of 2026-12-10, verbatim: "go as far as you can - figure out the level 2 crash, get frame perfect, etc." Priorities, in order:
  - A. Play-ahead: play on from round 2-2 (the worker is paused there, below).
  - B. Indirect surface: host the 70 alternate-decoding values (analysis and translator change, sized in docs/notes/indirect_targets.md section 7), most urgent sites first (01160E, 045F1E, 022DCC, then 04E3F8, 04E41E, 04EA5A).
  - C. Frame-exact: the goal is that the sound configuration equals the reference emulator on every frame of every default movie. NEW GAP found in this pass: round 2-1 (movie play_round2_1, below); next is the audio sample-stream comparison. That gap is closed: the earlier suspect (the timing of mid-frame VSRAM writes) was wrong, and the cause was a colour write within the first 860 mclk of an active line recolouring the row already drawn (docs/hw/platform_spec.md section 11).
  - D. Decompilation: the decompiled build (delivered steps under review 0016); the leaf verifier's step 1 is being re-made against e97321a.
  - E. Browser parity.
- Furthest point played with no stop, verified on the current build in this pass: round 2-1's flood arena won (about frame 34,852), round 2-1 cleared (about 35,280), round 2-2 at its start, frame 36,399 of movies/play_round2_1 (sound; FFE57D=04 x=40 y=336, no trap). Held runs the same inputs to the end with no trap but is still in round 2-1 there (x 3595). The play-ahead worker reports going further and pausing in round 2-2 in a closed pocket under a rock wall at frame 38,520 (no trap; movie play_round2_2 not delivered, not verified here).
- Both trap sites found in play are now EXECUTED by landed movies, counted on this pass's trace binary (`ristar-trace` instruction dump, transfers counted by the integrator): the owner's bonus-area trap 004982 -> 0049B2, 368 times in play_bonus_treasure (and in play_round2_1, which starts with the same inputs); the round 2-1 flood trap 045F1E -> 045F46, 249 times in play_round2_1 (frames about 34,600-35,100).
- `./dev test` on this pass's tree: the run (`./dev test`, 21:49-22:52) passed 33 checks in order and stopped at check-sdl-audio, a real-time check, with `FAIL: check-sdl-audio the back end dropped 28 game frames of audio` (a 177 ms host stall at load 16-18, other agents' test runs); the nine checks after it, never reached, were then run on the same tree as `./dev test TEST_CHECKS="check-sdl-input ... check-test-infra"`: `PASS: test 9 checks` (652 s); check-sdl-audio rerun alone: at load 4.1 `FAIL: check-sdl-audio the queue was empty after a paced frame` (one 80 ms stall at frame 3574), at load 3.0 `PASS: check-sdl-audio ... refills_after_start=0 host_stall_refills=0`. This pass changed nothing that runs per frame in that check (only the session directory chosen at start) (logs/0021p-batch.log).
- full test: 4456 s wall (3804 s to check-sdl-audio plus 652 s for the nine checks after it, the 'test total: wall=' lines tools/test_times.py printed for the two runs) under load 14-20, old serial form plus stages 0 and 1, with seven new long movies in the default list (0021o: 3395 s). check-sdl-audio failed twice under load (load 16-18: 28 game frames of audio dropped; load 4.1: the queue ran empty after one 80 ms stall) and passed alone at load 3; its owner is making it load-independent. The owner's target is every suite in 5 minutes or less; stage 1 (reference cache, parallel replays) is in, the remaining time is in the serial leaf verifier checks and the real-time paced checks, which stages 2-4 address. This pass also added seven long movies (148,250 frames) to the default list, which every whole-movie check replays (check-ref-pictures, check-hand). The ten slowest checks: check-hand 1469, check-ref-pictures 696, check-verify-leaf 478, check-indirect-surface 391, check-session 308, check-sdl-input 256, check-play 242, check-translate 149, check-sdl-audio 108 (the passing rerun), check-verify-tree 66 (the whole table: logs/0021p-batch.log; baseline: tests/infra/test_times.txt, updated from this run).

#### WHERE YOUR DATA LIVES (pass 0021p)

- `local/sessions/`: your recorded play (`.movie`), trap reports (`.trap`) and audio logs (`.audio`); `./play` and `build/ristar` write there by default (newest 20 kept).
- `local/evidence/`: videos and recordings made for you (the game beside the reference emulator, left = game, right = reference; a WAV of the game's own sound; `README.txt` says what each is and for which commit). Remade with `./dev evidence`.
- `local/deliveries/`: workers' deliveries.
- No make target touches `local/`: `./dev clean` removes only the compiled and generated products listed in mk/clean.mk, `./dev clean-cache` only the derived caches; `./dev check-local-kept` (in `./dev test`) proves that no target removes anything under `local/` or `build/work/`. `local/` is ignored by git.
- The sessions and evidence that were under build/ before this pass (build/sessions, build/sound, build/pictures, a status video) were deleted by an earlier `./dev clean`; the evidence set has been regenerated on the current build in `local/evidence/c8232be/` (2026-12-14, from commit c8232be: 4 side-by-side videos with 0 differing frames, the WAV); the set the platform worker made on 2026-12-10 stays beside it in `local/evidence/`. Older parts of this file still name build/sessions, build/sound and build/pictures: those are the old places.

#### TEST SPEED STAGES 0 AND 1: LANDED (pass 0021p: 247dfbb, 75af19c)

- Stage 0: `./dev clean` removes an explicit list of products (mk/clean.mk) and names any entry of build/ it does not know instead of deleting it; `./dev clean-cache` removes the caches. `PASS: check-clean`.
- Stage 1: reference-emulator captures are cached by content (reference binary, ROM, movie, command line) in build/cache/captures and verified on every read; movie replays run in parallel with output in list order; `./dev test` ends with a per-check time table against tests/infra/test_times.txt. `PASS: check-test-infra controls=14`.
- The cache proven on the real corpus: check-ref-pictures with the cache bypassed (`REFRESH=1`, every reference capture made again: 330 s) and warm (`reference captures: hit=15`: 247 s, at load 15-17) print PASS lines byte-identical to each other and to 0021o's, with all 30 per-movie measurements exactly at their stored floors in both runs. check-movies (`movies=15 configs=2`, 24 s) and check-game-sound (`movies=3 writes=1142985 differing=0 min_correlation=0.9620`, 23 s) print the same lines as in 0021o.

#### THE OWNER'S DATA OUT OF build/: LANDED (pass 0021p: 1c00407)

- Sessions default to `local/sessions/` (src/platform/session.c); `./play` says once if build/sessions/ still holds old files (it moves nothing). `./dev evidence` writes to `local/evidence/` and refuses any path under build/. `check-local-kept` (with its build/work case on) is in `./dev test`.
- Checks after the change: `PASS: check-local-kept cases=4 targets=clean,clean-cache planted=7 build_work=kept`, `PASS: check-session cases=11 replayed_frames=13699`, `PASS: check-play cases=16`, `PASS: sdl-input frames=1400 controller_cases=67`, `PASS: check-trap-report checks=7 trap_frame=843 edge='j 006C8E 004C4C'`; no core dump recorded (`coredumpctl list --since -3h`: none).

#### THE RE-TYPED PLAY-AHEAD MOVIES: LANDED (pass 0021p: 5b2bd6a)

Typed by the play-ahead worker on the fixed timing; verified here on this pass's build (inputs unchanged; each header now carries a VERIFIED line). Every run reaches its last frame with no trap; the place at the last frame (scene FFE57D, x, y; mode FFEA00, lives FFE578) and the last hash line are exactly as delivered.

| movie (frames) | where it ends (sound) | held | floors sound (equal/within 64 px) | floors held |
|---|---|---|---|---|
| play_bonus_treasure (11400) | round 1-2 start: 01, x 48, y 751 | same place | 11400/11400 | 11361/11363 |
| play_round1_2 (19500) | round 1 boss stage start: 02, x 48, y 959 | same place | 19500/19500 | 19452/19455 |
| play_round1_boss (25650) | round 2-1 start: 03, x 48, y 719 | same place | 25650/25650 | 23375/23532 |
| play_round2_1 (36400) | round 2-2 start: 04, x 40, y 336 | still in 2-1, x 3595 | 36400/36400 | 23411/23644 |
| play_continue_yes (18800) | 1-2 restarted: 01, x 48, mode 000C, lives 4 | same place | 18800/18800 | 18761/18763 |
| play_continue_no (18000) | GAME OVER: 0E, mode 0054, lives 255 | same place | 18000/18000 | 17961/17963 |
| play_continue_timeout (18500) | GAME OVER by time-out: 0E, mode 0054, lives 255 | same place | 18500/18500 | 18461/18463 |

- In the default list (movies/), so check-movies, check-ref-pictures and check-hand run them: `PASS: check-movies movies=22 configs=2`.
- NEW FIDELITY GAP (priority C), CLOSED: play_round2_1 in the sound configuration now equals the reference emulator on 36,400 of 36,400 frames (was 33,163; within 64 pixels was 36,397), and all 22 sound movies equal on every frame, 251,110 of 251,110 (measured by `./dev check-ref-pictures`). The gap was a picture difference on 3,237 frames from frame 25,672 (worst 132 px) and VSRAM on 1,423 frames, while RAM, VRAM, CRAM and the VDP registers were equal on every frame. The earlier suspect (the timing of mid-frame VSRAM writes in the platform's VDP) was wrong; the cause is the rule in docs/hw/platform_spec.md section 11: a colour write (colour memory or register 7) within the first 860 mclk of an active line, after the row is drawn, recolours that row. Its sound floor is stored at 36400/36400 and its held floor stays 23411/23644.
- The older desynced movies (play_bonus_treasure 12900 etc., trap_round2_1_flood, held_round1_boss) are replaced by these and not landed.

#### REVIEW 0014: LANDED (pass 0021p: 6cfa2fc)

- docs/reviews/0014-decomp-side-build.md, now redacted: its finding M4 describes fn_006C6C (the vertical-blank wait) in words; checked by the integrator: no code block and no routine listing in the file.

#### Open items

- The leaf verifier's step 1: being re-made against e97321a by its worker.
- docs/briefs/decompile-cluster.md and docs/briefs/README.md still say "until MF1" for the aliasing limit; that changes with the verifier's step 1.
- Names to correct in the names database: FFAEEC is the player's death state, not "level_end_state"; FFE5AE is the round's end x (bit 15 = cleared), not "hud_vram_offset".
- For the difftest owner: on DIVU/DIVS overflow the reference sets N=1 and C=0, the oracle core (and so the game) leaves N; 44 timing vectors show it (`result_notes=44`).
- oracle/rig.mk compiles src/platform objects without header dependencies (same gap mk/game.mk had); a clean oracle build is needed after a `struct cpu` change.
- mk/ref_pictures.mk's comment still calls floors.txt the strict table.
- `./dev worklist-summary` prints `eligible: 0 of <functions>` on a fresh build until `./dev movies-measure` has written the coverage.
- New products of the decompiled build and snapshots (for example build/check-snapshots in a worker's tree) must be added to mk/clean.mk's lists when they land; until then `./dev clean` keeps and names them.

#### Pass 0021o (history)


- (0021o's block, superseded by the top part) Updated by integration pass 0021o on 2026-12-10 at about 19:00 MST.
- The owner's instruction of 2026-12-10, verbatim: "go as far as you can - figure out the level 2 crash, get frame perfect, etc." Priorities, in order:
  - A. Play-ahead: re-type the desynced play-ahead movies on the fixed timing (list below), then play on from round 1-2.
  - B. Indirect surface: host the 70 alternate-decoding values (analysis and translator change, sized in docs/notes/indirect_targets.md section 7), most urgent sites first (below).
  - C. Frame-exact: the goal is that the sound configuration equals the reference emulator on every frame of every default movie (true in 0021o); next is the audio sample-stream comparison.
  - D. Decompilation: the decompiled build, its implementation step; the leaf verifier's step 1 must first be re-made on main (below).
  - E. Browser parity.
- Worker limit: 2 Opus workers plus the integrator; the cheaper tier starts at 4 when the decompiled build can take functions.
- Furthest point played with no stop:
  - on the current build (sound and held end at the same place): round 1-2 at x 4300, frame 27,999 of the held_round1_boss inputs (not landed: its boss route is desynced); landed: movies/round1_clear, round 1-1 cleared, round 1-2 to x 320 at frame 12,599, both configurations;
  - on the pre-timing-fix build: sound, round 2-1 flood arena won, frame 39,356 (the trap at 39,357 is fixed by 0021n's edge); held, round 2-1 at the tower, frame 27,999; predicted on the test rig only: round 2-2 at x 1271.
- `./dev test` on this pass's tree: `PASS: test 40 checks`, 3395 s, one run, nothing rerun (logs/0021o-batch.log).
- Full test: 3395 s (0021n: 3802 s); being cut by the test-speed task, target under 600 s. The five slowest checks take 2369 s: check-ref-pictures 980, check-hand 536, check-verify-leaf 363, check-sdl-input 248, check-session 242 (per-check table in logs/0021o-batch.log).
- Waiting for the next pass: the play-ahead worker's re-typed movies on the current build (DELIVERY-6 to DELIVERY-10 in MAIN/build/work/level-end-delivery/, seven movies; reported: bonus area, round 1-2, the round 1 boss, round 2-1 through the flood arena with 045F1E -> 045F46 executed, the continue branches, no trap). Not verified or landed in this pass: they arrived after its full test.
- POLICY (since 0021m): any indirect edge or entry found by any worker reaches the integrator in the same pass cycle as a database-only change.

#### STATIC FOLLOW-UP ROUNDS 1-3: LANDED (pass 0021o: deedd62, 6295d5a)

- Review 0015 (docs/reviews/0015-static-followup.md): ADOPT WITH CHANGES; two re-checks closed every must-fix.
- `check-indirect-surface` before: `proven=58 structural=594 observed_only=7 speculative=0 unknown=0 hand_reviewed=8` (self-test 16 cases); after: `proven=58 structural=561 sibling_excused=0 exceeding_writer=27 crash_excused=10 observed_only=3 speculative=0 unknown=0 hand_reviewed=1 spec_one_past_end=472` (self-test 54 cases). tests/indirect_surface/surface.txt now caps six numbers (its header explains the one-time resets).
- `check-callgraph-tables` passes (`tables=605 table_edges=5960`) and is in `./dev test`; the call graph is rebuilt when db/indirect_sites.txt changes.
- The predicted round 4-1 trap `UNKNOWN TARGET 012C0E from 012BF6` is fixed: 012BF6's table has the six slots its peer, the music byte table read at 012C6E, allows; fn_012C0E is in the build.
- 045F1E's hand record from 0021n becomes the derived `table 045F1E bra 045F22 4 10 sibling@01160E` (the same 10 slots); the edge `j 045F1E 045F46` stays.
- What it costs and what it changes: functions 5,300 -> 5,857 (`check-translate functions=5856 instructions=117127 untranslated=0`); generated C 27,748,059 -> 30,134,094 bytes; build/ristar 37,132,488 -> 40,340,592 bytes. 63 existing functions have different bodies because they are cut at new entries (some run today, e.g. fn_00A1CE).
- Proof that the exact build behaves as before: `trace-compare` with time against the rig: idle 3000 frames `identical instructions=34113899`, level1 3600 `41488909` (as in 0021n), round1_clear 12600 `143450779`, round1_long 14000 `159558457`; `check-ref-pictures`: every floor in both configurations measured exactly at its 0021n value (the PASS line is byte-identical to 0021n's); `check-timing-lead ... polls=710 ... nonzero=0`; `check-deferral-empty deferred=0`; `check-movies movies=15 configs=2`.

#### WHAT THE TRAP GATE GUARANTEES NOW, AND WHAT NOT

A trap (`TRAP UNKNOWN TARGET ...`) is the translation stopping at a jump it has no code for; it names the site, the target and the frame (docs/notes/play.md). In plain words, after this pass:
1. Every one of the 659 indirect jumps and calls in the game has a target set with a reason, and `./dev check-indirect-surface` re-checks each reason against the ROM and the database on every test run.
2. At the 10 `crash_excused` sites, every index value past the table that some code writes is either a target or a PROVEN crash of the original game: an odd address, an illegal opcode or a TRAP whose vector points at an endless loop at 000200. On a real console the game freezes there; the translation stops with a trap naming the site instead. Such a trap is a fault of the original game, not of the translation.
3. At 27 sites (`exceeding_writer`) a known written index value past the table is neither a proven crash nor yet a target. 70 of those values are valid code that starts inside an existing instruction (an alternate decoding the original can run); hosting them needs an analysis and translator change, queued next. Most urgent: 01160E, 045F1E, 022DCC (the variable family that already trapped once), then 04E3F8, 04E41E, 04EA5A.
4. 543 of the 599 table sites have no enumerated index writers, so their bound rests on the table's shape (structural), not on the values written; and only 76 of the 599 table sites are executed by any movie with coverage data.
5. The 472 speculative one-past-the-end entries (`spec_one_past_end`): for an inline table whose index is not enumerated, index COUNT runs the instruction right after the table, as 045F1E did in round 2-1. Each such instruction start is now an entry of its own, so that index no longer traps; it costs 471 functions and about 8 % more generated C.
- Still not structural or proven: observed-only 05752A (byte offset from an object field), 0559DC and 055830 (the object-script interpreter: six computed stores to +10 are not followed); hand-reviewed 006C8E (the interrupted-PC resume protocol).

#### LEAF VERIFIER STEP 1: NOT LANDED (review 0012 ADOPT WITH CHANGES, must-fix closed)

The delivery applied to main with offsets only, but its own check fails on main's tree (two hand-written functions shipped, timing fix in): `FAIL: check-verify-leaf accepted=14/15 mutants_rejected=77/78 open_attacks=1 failing=live_flags_dead_015FC8,alias-stack-queue-006474`:
- the new accepted fixture live_flags_dead_015FC8 assumes X is dead at 015FC8's exit; main's liveness table (5,299 functions, with 0021m's edges) has X live there (`live=...,X`), so the verifier rightly reports `flag_x`;
- the new mutant alias-stack-queue-006474 is still rejected, but first on `cpu_refresh_deadline` (a field the timing fix added to the harness) instead of the expected `register_a1`;
- `check-liveness` and `check-liveness-full`: `FAIL: liveness table-bound control: dropping the first pair of idle gave exit 2 and no trap`.
Each needs a decision by the verifier worker (a new fixture function, the mutant's expected reason under the timing fix, the control run against main's binary). The rebased patch is kept for that worker. Recorded condition from its re-check, for when it lands: liveness rests on recovered, not proven, table bounds at 465 sites; before any liveness-based result is installed in a game build, table jumps at those sites must be checked at run time against the site's target list; the tools refuse such installs today.

#### PLAY-AHEAD MOVIES DESYNCED BY THE TIMING FIX: NEED RE-TYPING

The play-ahead movies were typed against the pre-fix game, whose timing differed from the reference. On the fixed game (current build; both configurations end at the same place) they no longer go where their deliveries say. Each runs to its last frame with no trap; where it ends (scene byte FFE57D, position):

| movie (frames) | delivered as | on the current build |
|---|---|---|
| play_bonus_treasure (12900) | bonus treasure taken, 1-1 resumes | stays in round 1-1, x 2883 |
| play_round1_2 (24400) | 1-1 and 1-2 cleared, boss stage | stays in round 1-1, x 3523 |
| play_continue_yes / _no / _timeout (25700/27000/27000) | lives lost in 1-2, continue screen | stay in round 1-1, x 2883, lives 3 |
| play_round1_boss (35550) | boss defeated, round 2-1 | stays in round 1-1, x 4459 |
| trap_round2_1_flood (39400) | flood arena won, trap at 39357 | stays in round 1-1, x 4367; the 045F1E transfer never runs |
| held_round1_boss (28000) | held: boss defeated, round 2-1 | both configurations: 1-1 cleared, round 1-2 to x 4300 (no boss) |

None of these is landed; they wait in the play-ahead worktree (MAIN's build/work/ was emptied by 0021n's clean build). Landed: movies/round1_clear (its header holds on the fixed timing in both configurations) and the script of movies/user_round1_clear.

- The owner's recorded play: movies/user_round1_clear no longer clears round 1-1 on the current build. It stays in 1-1 (x 3015, frame 20500, no trap) in both configurations, and the reference emulator plays exactly the same frames (20520/20520 equal), so on correct timing the owner's inputs do not take Ristar into the bonus area; the movie's header now says so.

#### Open items

- The leaf verifier's step 1 (above): to be re-made on main by its worker; the delivery and the rebased patch are in that worker's worktree and this pass's build/work/0021o/.
- Review 0014 (docs/reviews/0014-decomp-side-build.md, on the decompiled build's design) is NOT in the repository: its finding M4 quotes the whole translated body of fn_006C6C, a ROM-derived routine listing (rule 1). It lands once that listing is replaced by a description.
- docs/briefs/decompile-cluster.md and docs/briefs/README.md still say "until MF1" for the aliasing limit; that changes with the verifier's step 1.
- Names to correct in the names database: FFAEEC is the player's death state, not "level_end_state"; FFE5AE is the round's end x (bit 15 = cleared), not "hud_vram_offset".
- For the difftest owner: on DIVU/DIVS overflow the reference sets N=1 and C=0, the oracle core (and so the game) leaves N; 44 timing vectors show it (`result_notes=44`).
- oracle/rig.mk compiles src/platform objects without header dependencies (same gap mk/game.mk had); the rig does not read the moved fields today (review 0011), but a clean oracle build is needed after a `struct cpu` change.
- mk/ref_pictures.mk's comment still calls floors.txt the strict table.
- `./dev worklist-summary` prints `eligible: 0 of <functions>` on a fresh build until `./dev movies-measure` has written the coverage.

#### Pass 0021n (history)

#### FRAME-EXACT TIMING: LANDED (pass 0021n: 1b29fec rules, 382e793 docs, cf4d6d5 test list)

- The game and the test rig now charge the 68000 rules of docs/hw/timing_spec_2.md (opcode-group costs, data-dependent bit, MULS, DIVU and DIVS costs, refresh skip, interrupt entry by E-clock phase, refresh after the interrupt test). `PASS: check-timing-lead movie=level1 first_difference frame=159 line=22 pc=004E52 lead=154 polls=710 lead_min=0 lead_median=0 lead_max=0 lead_mean=0.0 nonzero=0` (lead 0 on all 710 polls; was nonzero=688). The rig alone: `check-timing-lead-rig` the same. 353 instruction vectors: `PASS: check-timing-vectors vectors=353 time_differences=0 table_differences=0 result_notes=44`.
- Reference pictures, frames equal to the reference emulator (equal / within 64 px), before = the 0021m floors, after = measured on this pass's clean build:

  | movie (frames) | sound before | sound after | held before | held after |
  |---|---|---|---|---|
  | attract (9000) | 5282/5620 | 9000/9000 | 3515/3591 | 3766/3875 |
  | idle (3000) | 2683/2792 | 3000/3000 | 2624/2694 | 2597/2692 |
  | level1 (3600) | 2086/2313 | 3600/3600 | 3599/3600 | 3600/3600 |
  | options (3400) | 3399/3400 | 3400/3400 | 3399/3400 | 3399/3400 |
  | pause (3200) | 1757/1854 | 3200/3200 | 3199/3200 | 3200/3200 |
  | random (6000) | 2115/2669 | 6000/6000 | 5999/6000 | 6000/6000 |
  | round1_long (14000) | 1812/1987 | 14000/14000 | 13995/14000 | 13998/14000 |
  | sound_test (1740) | 1739/1740 | 1740/1740 | 1739/1740 | 1740/1740 |
  | boss_rush (5000) | 4999/5000 | 5000/5000 | 4999/5000 | 5000/5000 |
  | round_select (4400) | 3026/3027 | 4400/4400 | 3026/3027 | 4399/4400 |
  | sound_theater (4400) | 4399/4400 | 4400/4400 | 4399/4400 | 4400/4400 |
  | time_attack (5000) | 2510/2724 | 5000/5000 | 2510/2724 | 5000/5000 |
  | grab_b (7000) | 2128/2647 | 7000/7000 | 6999/7000 | 7000/7000 |
  | user_round1_clear (20520) | 1502/1963 | 20520/20520 | 1502/1963 | 19357/19540 |
  | round1_clear (12600, new) | - | 12600/12600 | - | 12599/12599 |

- The sound configuration is now the strict standard (tests/ref_pictures/floors_sound.txt). The held configuration is kept as a test option for game-versus-rig and no-trap checks with its floors at the measured values, because with the Z80 held the reference emulator and the real timing differ in ways the sound configuration does not show (review 0011, section A); its idle floor dropped 2624/2694 -> 2597/2692 by the coordinator's decision, no other floor dropped.
- Review 0011 (docs/reviews/0011-timing-fix-game.md): ADOPT WITH CHANGES. Both must-fix findings are resolved: MF1, the thirteen hand-written functions with deferred addresses are un-shipped (two remain, fn_0044AE and fn_0C8DC0, one instruction each; the thirteen stay in candidates/); MF2, mk/web.mk (and mk/game.mk) include the generated dependency files, so a `struct cpu` change rebuilds every object.
- DEAD END, recorded: hand-written functions with hand-written cycle charges and a deferral region (the events inside the function delivered at its end in one lump) cannot be frame-exact: the reference takes refreshes and interrupts inside them. `./dev check-deferral-empty` guarded that until 2026-12-18 and is retired (the decompiled build does not aim at exact timing). Resolved by the owner's decision above: hand-written functions go to the decompiled build, and the exact build stays pure translation (docs/notes/timing_lead.md section 12).
- Hand decompilation after the un-ship (`./dev worklist-summary`): `functions: total=5299 hand_decompiled=2 translated=5297`, `code bytes: total=321016 hand_decompiled=4 translated=321012` (both hand functions are one-instruction stubs). `check-hand functions=2 executed=2 never_executed=0 readability_debt=0`. A pilot of candidate writing is being prepared; its output goes under `local/deliveries/candidates/`, labelled "candidate, not accepted"; nothing is accepted before the fixed verifier re-runs it at 200,000 states. A writer whose body is equal on comparison but refused by the lint on an honest shape reports the shape and stops on that function; it does not rewrite the body until the lint is quiet (AGENTS rule 16). The pilot's yield table counts such refusals, grouped by the shape refused. A new exemption to the lint is written only by the orchestrator, in the open, as a narrow definition plus controls that must be refused, and only for a shape seen on at least three functions; everything else stays refused and the function waits.
- The leaf verifier's names-identity and readability-debt self-tests now use a fixture and a private debt list, so they pass whichever functions are shipped (22841d3): `PASS: check-verify-leaf accepted=14 mutants_rejected=74/74 open_attacks=1`.

#### TRAP AT 045F1E (round 2-1 flood arena): EDGE LANDED (04e860a)

- Found by play-ahead on the pre-fix build: `UNKNOWN TARGET 045F46 from 045F1E kind j` at frame 39357, the frame the flood arena is won. 0117F8 writes state 0x24 and the jump table at 045F1E had slots for 0 to 0x20 only; index 0x24 runs the code right after the table (045F46). Edge `j 045F1E 045F46` added; the site's record is now `table 045F1E bra 045F22 4 10 inline@045F46` (still structural; the form the static follow-up's new gate also accepts). `check-indirect-surface` before and after: `proven=58 structural=594 observed_only=7 speculative=0 unknown=0 hand_reviewed=8`.
- Verified on the timing where the trap was found: eb8e684 without the edge stops at frame 39357 with that trap; eb8e684 plus the edge runs the same movie to frame 39399 in round 2-1, frames 0-39356 identical. On the current build the movie no longer reaches the arena, so the edge has not yet been executed there.
- A STRUCTURAL bound was refuted by a state value written elsewhere (the table's bytes ended at 045F46, the index did not), so "structural" is weaker than it sounds; the static follow-up is extending the gate to check the writers of table indexes.

#### PLATFORM: THE PAD TAKES OVER, AND AN AUDIO LOG (pass 0021n: 0a5cdc5, eee5b72, 272629b, afbf529)

- Once a controller has given any input in a session, the keyboard's game keys (arrows, A/Z, S/X, D/C, Return) are ignored until the game ends; Ctrl+Q, F11 and Alt+Return keep working. `./play --keyboard-too` keeps both. This stops Steam's desktop layout from doubling the pad's presses as keys (pad A typed Return = Start and paused the game).
- What `./play` prints about the controller: at start `ristar: controller: <name> (GameController mapping) is player 1` (or `ristar: no controller seen by SDL (keyboard only)`); for a Steam Controller once more `ristar: Steam Controller: while Steam runs, its desktop layout may also type keys and open Steam's keyboard; the remedy is in docs/notes/play.md, "Steam controllers"`; on the first pad press `ristar: controller in use, keyboard game keys ignored (--keyboard-too to keep both)`.
- The audio log: beside every session movie, `build/sessions/<date>-<time>-<pid>.audio`, one line per audio refill (an audible gap) and per frame over its 16.7 ms budget, with totals at the end; when a refill happened the exit line names the file.
- Decision: the session-writer thread was NOT built. Measured on this machine the longest session write was 3.1 ms (4 of 200,000 over 1 ms) against a 64 ms audio queue, and a thread would weaken the kill-safety of the recording; it is built only if an `.audio` log ever shows a refill next to a slow session write.
- Only the owner can verify: the switch line on the first press of their Steam Controller; that Return (pad A) no longer pauses the game; the Steam-side remedies in docs/notes/play.md ("Steam controllers").
- Checks on this pass's tree: `PASS: check-play cases=16`, `PASS: sdl-input frames=1400 controller_cases=67`, `PASS: check-session cases=11 replayed_frames=13710`, check-trap-report, check-sdl-audio, check-backend-sdl, check-game-objects, web-check, check-clean-build all PASS; no core dump recorded by these runs (`coredumpctl list` since 13:57: none).

#### Pass 0021m and older (history)

#### THE OWNER'S SECOND REPORT: EXPLAINED AND FIXED (pass 0021m: 6c8b5dd and the merge commits, movie `a4a8484`)

- What happened: a real trap, `TRAP UNKNOWN TARGET 0049B2 from 004982 kind j`, at frame 10274 of the owner's session (build/sessions/20261210-071019-3435017.movie, scene_id FFE57D=28), after the owner finished round 1-1's play and while the game entered the ROUND 1-1 BONUS AREA through the bonus star handle. Main's database had site 004982 with targets 004284, 00499C, 0049A6, 0049BC; 0049B2 was one of the 62 edges found by the coverage worker and held in a worktree.
- Reproduced on the pre-merge binary: `./dev -- build/ristar-headless --rom rom/ristar.md --movie build/sessions/20261210-071019-3435017.movie --frames 10400` -> `UNKNOWN TARGET 0049B2 from 004982 kind j`, exit 3, report at frame 10274.
- Fixed by the merge: the same command with `--frames 14000` on the merged binary: exit 0, no trap; after frame 10274 the frame-buffer hash differs on 3,708 of 3,726 frames (the game runs on: the bonus area with its countdown timer; pictures at 10000/10500/11000/12000/13500 under build/work/0021m/owner14k-pics/frames).
- The session continued into a permanent movie, movies/user_round1_clear.txt (`a4a8484`): the owner's inputs to 10273, idle while the bonus area's 60 s timer runs out, then inputs found by a fork search on the game: the guardian worm, the goal handle, round clear at about 15680, NEXT AREA DARK WOODS, round 1-2 from 16430, play to frame 20520. Sound configuration: exit 0, no trap, last hash `20519 6c59e96c 91d94177 1ee17dbd 29aceeab a1ad6c9a dfbab4f5`. z80-held: exit 0, no trap (stays in 1-1: the inputs part from the sound run at 5548). Floors 1502 1963 in both tables (the reference emulator parts from both configurations at about frame 1386, so the floor measures the reference's timing, not this route).
- The owner's controller report, verbatim: "pad a also paused the game, pad y opened the keyboard, so we were sending pad presses and keyboard presses the whole time." Confirmed: Steam's desktop layout types keys while SDL also reads the pad. Decided fix, queued as the next platform task: once a controller has produced input in a session, keyboard game keys and Return are ignored for the rest of it (`--keyboard-too` restores both; Ctrl+Q, F11, Alt+Return keep working). Y opening Steam's on-screen keyboard cannot be fixed inside the game (remedies in docs/notes/play.md).
- The owner heard one audio stutter in about 171 seconds. Queued: a side file per session logging underruns/refills and over-budget frames, and moving the session's file writes off the audio-critical path.
- The trap report and the session recording worked as designed on a real stop: the .trap file beside the .movie named the site, target, frame, scene and the last 32 transfers.

#### WHEN THE GAME STOPS IT SAYS WHY (pass 0021m: c0d2e81 cbd1ac1 6f6030f 4480a37 88a80bf)

- Every 68000 trap writes a report (site, target, kind, frame, session, binary, build commit, function and database-edge counts, scene bytes, registers, 8 stack longwords, the last 32 indirect transfers) next to the session movie (`./play`), next to the `--out` directory, or in traps/ beside the binary; the exit line names it and `./play` prints how to send it.
- `./dev trap-to-db REPORT=<file>` turns a report into a proposed database edge and a regression movie (the session's inputs up to the trap); it writes nothing without `APPLY=1`.
- Guarded by `./dev check-trap-report` (in `./dev test`): `PASS: check-trap-report checks=7 trap_frame=898 edge='j 006C8E 004C4C'` (a real trap from a function table without one target; the database is not touched).
- Crash tests no longer dump cores: check-play and check-session load a test-only preload library (tests/sdl/no_core_dump.c) that makes the game process not dumpable; the shipped game still dumps a core on a real crash. The two dumps of 05:46 and 05:58 today (pids 3337393, 3351274) were this checkout's build/ristar, SIGSEGV, started by check-play case h_sdl_crash_retry before that fix. No dump from this checkout during this pass's full test. Six dumps since 07:34 come from the timing-fix worktree (t3-e52a2b4f-..., base e21f369, which predates the fix; its check-play case i_sigsegv): it stops when that worktree is rebased onto main.
- check-backend-sdl now runs inside tests/sdl/without_devices.sh (its output: `ristar: no controller seen by SDL (keyboard only)`), so a plain `./dev test` can never open a real controller.

#### THE MERGE (pass 0021m: 6c8b5dd 57ede0d 50221a0 3c99a27 62f260e 5a23b93)

- Static indirect-target database: db/indirect_sites.txt gives a reason for every indirect site; `./dev check-indirect-surface`: `proven=58 structural=594 observed_only=7 speculative=0 unknown=0 hand_reviewed=8` (self-test: 16 cases, each fails as intended). "Structural" means the targets come from reading a jump or call table between bounds the analysis justified (the next table, invalid data, control code); for a player that means an out-of-range index into one of about 575 such tables would still trap. Review 0010 (docs/reviews/0010-static-indirect.md) is answered by this version.
- Coverage: 62 new edges and 10 entries in the database; 5 new default movies (round_select, time_attack, boss_rush, sound_theater, grab_b) with floors in both configurations (new lines only, no stored number changed); 61 long movies and `./dev check-movies-long`.
- Timing-lead diagnosis: docs/notes/timing_lead.md, docs/hw/timing_spec_2.md, oracle-side instrumentation; `check-timing-lead` (in `./dev test`, documenting mode): `first_difference frame=3 ... polls=710`.
- The idle trap (`UNKNOWN TARGET 03469C from 03467C kind j`) is FIXED: movies/idle.txt to 40,000 frames, sound configuration, pre-merge binary: trap at frame 20049, exit 3; merged: exit 0, last hash `39999 c99aa368 20e7228a 340ec973 5e6d483a 8e2318e6 3a7b677b`.
- Also: FFE693 names-database correction; leaf-verifier fixture clean_012062 replaced by clean_013984.
- Counts: `functions: total=5298 hand_decompiled=15 translated=5283`, `code bytes: total=321016 hand_decompiled=304 translated=320712`.

#### A FRESH CHECKOUT BUILDS (pass 0021l: b63a8a7, 21a72bb, 5f98a0a)

- `./dev build` (and so `./play`) from an empty build/ used to stop with `'names.h' file not found` (only check-names wrote build/gen/names.h). build/gen/names.h now has its own rule (mk/names.mk) and the hand objects and their dependency files depend on it (mk/game.mk, mk/web.mk). From nothing: about 1m50s (worker measurement in its clean worktree; `PASS: test 30 checks` there from an empty build/).
- Also: the decompressor runner links the gen files the translator chose (no literal gen_000.c); check-game-sound depends on its reference captures; check-assets-levels builds first and FAILS when its movie part does not run (`PASS: ... verified=37 movie=ok`).
- Guarded by `./dev check-clean-build` (in `./dev test` after check-translate; heavy): copies the tracked files into build/work/check-clean-build/tree, translates from nothing, resolves every game binary's rules and preprocesses every game object. `PASS: check-clean-build files=899 gen=46 objects=157 rev=5f98a0a` (10 s); on the unfixed 5c69df3 it fails with `'names.h' file not found`. Without CLEAN_BUILD_REV it checks the tracked files as they stand in the working tree: during this pass that failed inside the platform worker's in-progress edit (its mk/game.mk lists src/platform/trap_report.c, which is still untracked), which is the check doing its job; that worker must commit trap_report.c together with that line.
- Known gaps: build/oracle/musashi/m68kops.c has no rule of its own (written as a side effect of m68kops.stamp; `make build/oracle/musashi/m68kops.o` from nothing stops with "No rule to make target"; proposed fix in oracle/m68k.mk: `$(MUSASHI_OBJDIR)/m68kops.c $(MUSASHI_OBJDIR)/m68kops.h: $(MUSASHI_OPS_STAMP) ;`). check-clean-build checks dependency-file and link rules, not compile rules (it does not compile). The heavy lock in `dev` is per checkout (flock on the checkout directory), not shared between worktrees.

#### THE OWNER'S BUG REPORT, PASS 0021k (1f66b5d, fdf638c, 7b7314a, 9e2b7d1)

- (1) "It crashed whenever I hit 'B' on the controller": FIXED. Escape does nothing in play; quit is Ctrl+Q or closing the window; every exit prints one `ristar: exit: <reason>` line and `./play` repeats it last (1f66b5d). Checked by check-play `cases=16`, sdl-input (Escape injected at frame 100 of a 300-frame run: the run ends `ristar: exit: reached --frames 300`), check-session `cases=8`.
- NEW FINDING: SDL opens the owner's Steam Controller as a real game controller by itself (the game printed `ristar: controller: Steam Controller (GameController mapping) is player 1` on this machine; pad X = Genesis A, A = B, B = C, Start = Start). So on the night of the report the pad worked AND Steam's desktop configuration typed Escape for B at the same time. With Escape ignored, the remaining suspected problem is that Steam may still type Return for the pad's A, which is Start (pause). Unverified; needs the owner. Remedies to try are in docs/notes/play.md ("Steam controllers": add `./play` to Steam as a non-Steam game, take the pad out of the desktop configuration, or `SDL_JOYSTICK_HIDAPI_STEAM=0 ./play`).
- (2) "Crashed after the first level": still not reproduced. The owner's next session is recorded to build/sessions/ and replays exactly in the headless binary.
- The SIGSEGV of pid 2729214 (2026-12-09 22:34): explained, SDL and not the game (SDL3 3.4.20's Wayland start-up dereferences NULL on a socket that accepts the connection and then closes it; docs/notes/play.md). `./play` now treats that crash as a display that did not work and retries the next one (check-play case h_sdl_crash_retry).
- Tests never open the owner's devices (AGENTS.md rule 14): every SDL check runs with an empty /dev/input and /dev/null over /dev/hidraw* (tests/sdl/without_devices.sh, or check-play's own namespace), except check-backend-sdl (mk/backend_sdl.mk runs build/tests/test_backend_sdl, whose plat_init opens controllers, without the wrapper): pass 0021k ran `./dev test` inside the wrapper for that reason. Wrapping check-backend-sdl is a follow-up edit to mk/backend_sdl.mk.
- Blocked: nothing.
- Worker limit now: 3 Opus workers plus the integrator. AGENTS.md hard rule 14 (e1f44f3): no system-wide side effects outside the repository and its worktrees (no input devices, nothing under the owner's home outside the repository unless listed, no process left running, no window on the owner's desktop unless the task says so; ask first).

#### SOUND IS IN (pass 0021j: 9da312d, cd755df, 60e275a, d067bca)

- The translated Z80 sound driver (C generated under build/gen/z80, no interpreter), the YM2612, the PSG and the 48 kHz stereo mixer run inside the game; `build/ristar` plays through SDL and, if no audio device opens, prints one line (`ristar: audio unavailable: ...; sound is off, video only`) and runs with video only (exit 0).
- How to hear it: `./play`. Recorded evidence (under build/, not committed): build/sound/round1_long_2min.wav (120.15 s) and build/sound/level1.wav (60.08 s), both 48 kHz, 2 channels, 16 bit, about -20 dBFS RMS. To write a WAV yourself (README): `./dev -- build/ristar-headless --rom rom/ristar.md --movie movies/level1.txt --frames 3600 --wav level1.wav`.
- Two configurations (docs/notes/sound_wiring.md, "Two configurations"):
  - **sound**: the default in every binary; the game as played; its reference-picture floors are tests/ref_pictures/floors_sound.txt.
  - **z80-held**: `--z80-held`, a test option of the headless and trace binaries only (`build/ristar` refuses it with exit 2); the Z80 never runs; equal to the pre-sound game and held to the strict floors in tests/ref_pictures/floors.txt (unchanged).
- SDL audio, ten minutes (worker measurement, short form re-run by the integrator in check-sdl-audio): 36,000 frames, no underrun, queue 35-63 ms, bounded, 59.7 % average headroom per frame. The integrator's one-minute run in `./dev test`: 3600 frames, 0 refills, queue 1733-2945 frames, growth -12, headroom 59.5 %.
- KNOWN OPEN DEFECT: with sound on, the game and the reference emulator diverge into a different playthrough from about frame 414: the 68000 reaches the sound driver's busy-byte poll 28-133 master clocks early. Sound floors per movie (floors_sound.txt, equal frames): attract 5282/9000, idle 2683/3000, level1 2086/3600, options 3399/3400, pause 1757/3200, random 2115/6000, round1_long 1812/14000, sound_test 1739/1740. A bounded diagnosis is queued.
- Also open: the level1 audio envelope dips at seconds 4-6 before any differing poll (unexplained).

#### THE OWNER PLAYED IT (2026-12-09 night)

- He got through round 1-1 with `./play` and reported: "It crashed whenever I hit 'B' on the controller and after the first level."
- (1) B on his controller was the Escape key: Steam's desktop configuration maps the pad's B to Escape and A to Return when the game is not a Steam game, and the SDL back end quit silently on Escape with exit 0. The grab itself runs clean (movie grab_b, 7,000 frames, in a worktree). Decided fix, in progress (platform task): Escape does nothing in play; quit = closing the window or Ctrl+Q; every exit prints its reason; every interactive session is recorded to build/sessions/; the controller SDL opened is named at start. Until then: play on the keyboard, or add `./play` to Steam as a non-Steam game.
- (2) "After the first level" is NOT reproduced: no scripted route finishes round 1-1 (furthest: x 5528 of 5816, no trap); level clear, tally and the natural transition into 1-2 are untested. The owner's binary lacked 62 indirect edges that the coverage worker has since found in a worktree, so the cause may already be fixed there; being checked.

#### A TRAP ANY PLAYER COULD HIT (FIXED in pass 0021m)

- `UNKNOWN TARGET 03469C from 03467C kind j` appeared when the game was left running with an idle pad (attract loop at about frame 20,040, about five and a half minutes). Fixed by the merge (above): 40,000 idle frames, no trap.

#### Work that was in worktrees (LANDED in pass 0021m)

- STATIC INDIRECT-TARGET DISCOVERY (worktree /home/carter/Projects/code/worktrees/scratch/t3-7367c545-b1846ccdc406fa20/2026-12-09-ristar-usa-europe-august-1994-ffa31d58): 659 indirect sites classified; first result claimed 649 complete / 5 observed-only / 5 unknown. Review 0010: ADOPT WITH CHANGES, four must-fix (structural table bounds counted as complete and refuted at three sites; three wrong hand-written sets; a gate that trusts const/noise lines; a wrong merge prediction); fixes in progress; the honest counts come with the fixed version.
- COVERAGE MOVIES (worktree /home/carter/Projects/code/worktrees/scratch/t3-67ef0ed3-2761258468052e49/2026-12-09-ristar-usa-europe-august-1994-ffa31d58): 62 new edges, 10 entries, 61 long movies; round select reaches every round 1-6 (-1, -2, BOSS), 7-1, 7 BOSS and LAST BOSS; time attack all 12 bonus areas; continue yes/no; no boss defeated; no natural level clear.

#### Pipeline lesson (pass 0021i)

- The leaf verifier passed 10 of 10 pilot functions but the game-level checks rejected 4 (one hardware write; three whose deferral lowers reference-picture floors): eligibility must exclude hardware writers, and acceptance must run the picture floors.

- Is the game visibly correct? In the z80-held configuration yes, on the evidence below. `./dev check-ref-pictures`, run inside `./dev test` by pass 0021j on the game with the 15 hand-written functions and their deferral set, keeps every movie at its stored strict floor with the Z80 held and at its sound floor with sound on. The game is also equal to the test rig on all six columns of every frame of every movie (pass 0021f) and, with the hand-written functions, equal to the game without them (below):

  | movie | equal / frames | within 64 px |
  |---|---:|---:|
  | level1 | 3599 / 3600 | 3600 |
  | options | 3399 / 3400 | 3400 |
  | pause | 3199 / 3200 | 3200 |
  | random | 5999 / 6000 | 6000 |
  | sound_test | 1739 / 1740 | 1740 |
  | round1_long | 13995 / 14000 | 14000 |
  | idle | 2624 / 3000 | 2694 |
  | attract | 3515 / 9000 | 3591 |

  What remains is parked: in one CPU-heavy intro cutscene and in the attract demo our run is 1-12 frames ahead of the reference with the same content (docs/notes/frame_differences.md). Side by side with the reference: build/pictures/idle_side_by_side.mp4, build/pictures/level1_side_by_side.mp4, build/pictures/round1_long_side_by_side.mp4; contact sheets build/pictures/*_contact.png (under build/, not committed).
- `./dev test` (pass 0021k, run inside tests/sdl/without_devices.sh): `PASS: test 32 checks`, wall 1832 s, `dev: memory peak 470M of cap 5G` (logs/0021k-batch.log); new in it: check-sdl-input (`frames=1400 controller_cases=45`) and check-session (`cases=8 replayed_frames=10108`); check-play `cases=16`, check-game-objects `binaries=6 objects=162 symbols=32439`, check-hand `functions=15`, held floors exactly as stored, sound floors exactly at floors_sound.txt.
- `./dev test` (pass 0021j, sound in, 15 hand-written functions): `PASS: test 30 checks`, wall 1664 s, `dev: memory peak 607M of cap 5G` (logs/0021j-batch.log). New in it: check-play (`cases=11`), check-movies (`movies=8 configs=2`), check-game-sound (`movies=3 writes=1143029 differing=0 min_correlation=0.8789`), check-sdl-audio. Also inside: check-hand `functions=15`, check-game-objects `binaries=6 objects=160 symbols=32323`, check-ref-pictures held at the strict floors and sound at floors_sound.txt. Run separately in 0021j, all PASS: check-sound (`differing=0 ... hash=8f4516cbf7d28939`), check-ym `cases=75`, check-audio `cases=28`, check-z80, web-check (`idle600=equal level1_1400=equal fps=59.9`).
- Correction: the earlier statement that `./dev test` exceeds the 5 GB cap was wrong. The kill at 12:02 was a machine-wide out-of-memory event caused by another project's agent (scope t3code-claude-87eef25f, 9.5 GB memory plus 14.3 GB swap at peak); `./dev test` peaks at about 0.6 GB (618 MB then, 418 MB in this pass). `dev` now tells a cap kill from an out-of-memory kill outside the command (commit 4d13652, check-heavy-lock).

### Priorities (decided by the project coordinator on the owner's behalf, 2026-12-09)

The owner: "I just want to play the game as a native app, without an emulator. Decompilation and recompilation."

1. The owner can sit down and play, with sound:
   - a one-command `./play` that works from a bare shell: committed in pass 0021i (9e0531c), below;
   - sound in the game: works in a private copy with 0 differing sound writes against the reference on three movies; being landed with two named configurations, "sound" (the default for every player) and "z80-held" (a headless test option that keeps the strict reference-picture floors as stored);
   - KNOWN OPEN DEFECT: with sound on, the game and the reference emulator diverge into a different playthrough from about frame 414, because our 68000 reaches a busy-byte poll 28-133 master clocks early. A bounded diagnosis of that timing lead is un-parked;
   - real-time behaviour in a real window; game controller;
   - a trap report file with an input log, and `./dev trap-to-db`;
   - movies reaching every round (in progress in a separate worktree, in the held configuration).
2. The decompilation pipeline: the target shape of docs/notes/decompile_target_shape.md, adopted with the changes of review 0008. Timing stays exact during the migration and is retired deliberately at the end (decided; no longer an open decision for the owner). The experiment on retiring the timing model is DEFERRED until the game is playable with sound and the pipeline is producing. Bulk work in today's (stage-1) form is stopped.
3. The browser build keeps pace, after priority 1.
- Parked: nothing else.

### User bug: no window from a bare terminal (FIXED by `./play`, 9e0531c)

- On 2026-12-09 the owner ran `./dev -- build/ristar --rom rom/ristar.md` from a terminal without DISPLAY or WAYLAND_DISPLAY and got `plat_init: SDL_Init failed: No available video device`; with `WAYLAND_DISPLAY=wayland-1` set it runs. Until then no check had ever opened a real window.
- Fixed by `./play` (commit 9e0531c): it finds the desktop's Wayland or X socket and an audio route when the variables are unset, never overrides DISPLAY / WAYLAND_DISPLAY / SDL_VIDEODRIVER set by the user, downloads nothing, and starts the game through `./dev`. Fallback: `WAYLAND_DISPLAY=wayland-1 ./play`.
- `./dev check-play` (pass 0021i): `PASS: check-play cases=11`, 35 s, on a headless weston inside private namespaces (Wayland, X11, explicit display, retry on the next display, no display, audio failing, no audio route, ROM missing or wrong, key help equal to the backend's bindings). It is not yet in `./dev test` (added with the sound landing).
- `./play` rebuilds when the tree is stale and then waits for the heavy lock, so while agents are working a start can take minutes.
- Not verified by any machine: the fullscreen toggle, keyboard focus and key response in the real window, a real controller, sound from the speakers. The owner played round 1-1 with `./play` on 2026-12-09 night (above).
- `./dev check-play` is in `./dev test` since pass 0021j; its case e_audio_fails now expects the game's own notice (`no sound: the game could not open audio`), since the game runs with video only instead of being restarted by the launcher (d067bca).

### Interruptions today

- About 21:00 MST the owner paused all work to free the machine; three agents were stopped mid-task: the first 0021i integrator (in its hidden-seed acceptance, nothing committed), the sound-landing worker (private copy under build/work/sound-hooks/, nothing in the shared tree) and the coverage worker (separate worktree). The resumed integrator's stock-take found: HEAD eaf587e, nothing staged, no sound-patch path changed in the shared tree, a half-accepted batch (8 functions in src/game/hand/ and 8 lines in replacements.txt, ./dev test never run); it moved that state aside (build/work/0021i/dead-integrator/) and re-ran the acceptance from the candidates.
- About 12:45 MST the account's usage limit stopped four workers and the 0021g integrator. About 15:00 an account billing error stopped the next integrator and one worker again.
- A recovery stock-take (build/work/recovery/REPORT.md, not committed) found three components complete and passing (the verifier's game side; the leaf verifier with candidates and briefs; the sound module), the names tool resumable, and the level extractor broken.
- Lost: the written reports of two workers (the verifier game side and sound; their results survive in their PROGRESS files), and review 0007 of the sound module (six findings were noted, no review file). Review 0007 is not redone: the sound hooks get a review after they are in the game.
- Rule since then: integrate as soon as a worker finishes a verified piece; every worker keeps build/work/<task>/PROGRESS.md. Worker limit (pass 0021j): 3 Opus workers plus the integrator.

### Hand-written functions in the game

- Linked into the game: 15 (src/game/replacements.txt): 0044AE 004E5E 015FC8 02B758 05844A 0C8A98 0C8DC0 0C9D4E 0C9D78, and from the pilot (pass 0021i, bab689d) 004D10 00661E 01045A 006A7E 041F34 008F32. 13 of them are executed by the recorded movies; 015FC8 and 02B758 by none. 2 of the 15 (0044AE, 0C8DC0) are one-instruction stubs.
- `./dev worklist-summary` (pass 0021i): `functions: total=5202 hand_decompiled=15 translated=5187`, `code bytes: total=318264 hand_decompiled=304 translated=317960` (0.29 % of functions, 0.10 % of bytes); `hand_decompiled functions: stubs=2 (4 bytes) with_logic=13 (300 bytes)`.
- `PASS: check-hand functions=15 executed=13 never_executed=2 readability_debt=4` (pass 0021i, 398 s).
- Readability follow-ups (accepted, not on the tool's debt list; review 0009): 008F32 uses a wrapper `pair_longword` and two local offset defines to get past R5 instead of a database layout for the 8-byte hint_handler_pair_table row; 006474 was rejected (below), but its comment states a verifier-generated state as a game fact and needs rewording before it is offered again.
- Pilot rejections (pass 0021i; candidates/fn_<ADDR>/REJECTED.txt, uncommitted): 00460A stores to the VDP control port, so check-hand stops on `DEFER VIOLATION pc=00461C address=C00004`; 0053FC, 006474 and 004A6C each pass check-hand (equal to the no-hand game) but their deferral set moves the game off the reference emulator below the stored floors (0053FC: options 3398 < 3399; 006474: round1_long 1812 < 13995; 004A6C: round1_long 13709 < 13995), found by re-running on subsets. Lesson: leaf eligibility must exclude stores outside RAM, and acceptance of a frequently called function has to include check-ref-pictures until the timing model is retired.
- `./dev worklist-summary` (pass 0021h, before the pilot): `functions: total=5202 hand_decompiled=9 translated=5193`, `code bytes: total=318264 hand_decompiled=150 translated=318114` (0.17 % of functions, 0.05 % of bytes). Split: `hand_decompiled functions: stubs=2 (4 bytes) with_logic=7 (146 bytes)`; of all functions `stubs=118 (354 bytes) with_logic=5084 (317910 bytes)` (a stub is one instruction). The summary now reads the coverage of all eight movies: `eligible: 627 of 5202`; `verify-leaf-eligible` counts 683 by its own rule, 51 of them in `TIER=pilot`, including the ten pilot functions 004D10 00661E 0053FC 006474 01045A 006A7E 041F34 008F32 00460A 004A6C.
- Readability debt: 4 of the 9 shipped functions break the mechanical readability rules and are listed in src/game/hand/readability_debt.txt (004E5E R3,R5; 05844A R4,R5; 0C9D4E R5; 0C9D78 R5); the list may only shrink, and check-hand fails if a listed function's broken rules change.
- Evidence: `PASS: check-hand functions=9 executed=7 never_executed=2 readability_debt=4` (pass 0021h, with the names of this pass in names.h; logs/0021h-batch.log). The description below is from pass 0021g and still holds. What it proves: the shipped files are byte-equal to their verified copies; the game with the 9 functions equals the game without them in all six columns on every frame of the eight movies; and the game equals the test rig under the same deferral set, instruction for instruction with times, on idle (3000 frames, 34,118,407 instructions) and level1 (3600 frames, 41,468,814 instructions); a game built for that set against a rig with an empty set fails, as required. What it does not prove: anything about 015FC8 and 02B758 (no movie executes them; the leaf verifier is their only evidence), or about the inputs the movies never give the other seven. Each of the 9 also passes `verify-leaf` with two hidden seeds at 200,000 states in this pass.
- Review 0006 (docs/reviews/0006-leaf-verifier-hardening.md): GO WITH CONDITIONS. All 35 candidates pass with a hidden seed and 65 of 65 mutants are rejected, but:
  - MF1: the verifier does not generate overlapping (aliased) memory operands, so an honest reordering that is wrong only when two pointers alias can pass;
  - MF2: the names header is not part of the verified identity;
  - MF3: readability is checked by eye only; 10 of the 17 non-stub candidates break the brief's naming rule, four of them already shipped (004E5E, 05844A, 0C9D4E, 0C9D78);
  - MF4: the hidden seed leaks in failure reports (and, seen in this pass, in the harness's command line while it runs), and the nine shipped functions were accepted with a visible seed;
  - MF5: verify-leaf queues behind the global heavy lock;
  - MF6: pointer-type lint and harness fingerprints;
  - MF7: ROM writes and odd addresses;
  - MF8: replay of real entry states from the movies.
  Conditions: MF2-MF5 before a ten-function pilot on the cheaper tier (ceiling 12 instructions, no sync points; list in the review's section E1); MF1 and MF6 before a swarm (ceiling 30 instructions, 2 sync points); strong-worker clusters up to 80 instructions and 8 sync points. First cluster proposed: the sound sequence command handlers 0C9CDE-0C9D84 (17 new functions plus four to redo).
- Leaf verifier after review 0006 (pass 0021h, commit 6ced13e; each line checked by the integrator, logs/0021h-batch.log):
  - MF2 done: accepted.txt records `names_used` (every names.h identifier the source spells, with its value); check-hand fails with `names changed: ...` if one changes, and `verify-leaf` reports the names header's digest.
  - MF3 done: readability rules R1-R6 and R10 are errors (`FAIL: verify-leaf ... readability`), R7-R9 warnings; probe: a `goto` gives `R1 error`, a local named `d0` gives `R2 error`.
  - MF4 done: the hidden seed (VERIFY_SEED_FILE, at least 2^40) goes to the harness on stdin; output and result.txt show `seed=(hidden seed)` and a digest; probe with a 63-bit seed: its digits in no output, result.txt or `ps` sample; `hand-accept` refuses without VERIFY_SEED_FILE and refuses SEED=; the nine shipped functions were re-accepted with a hidden seed, sources unchanged.
  - MF5 done: `verify-leaf` takes one of 3 verification slots instead of the heavy lock; probe: four runs started at once, at most three harnesses at a time, the fourth waited, all passed. `./dev hand-accept-batch` verifies a list in parallel (DEST= for a scratch destination; probe: accepted=3 rejected_readability=1, src/game untouched).
  - Open: MF1 (aliased operands), MF6 (pointer lint, harness fingerprints), MF7 (ROM writes, odd addresses), MF8 (replay of movie entry states).
  - Self-test: `PASS: check-verify-leaf accepted=14 mutants_rejected=74/74 open_attacks=1`.
  - One `verify-leaf` run takes about 10 s of harness time at the default 20,000 states (20-45 s wall in this pass including the compile); three run at once.

### Design direction: the target shape of a decompiled function

- docs/notes/decompile_target_shape.md, reviewed in docs/reviews/0008-target-shape.md: verdict ADOPT WITH CHANGES (commit a71aa8a).
- Today's hand-written form ("stage 1": the cpu structure, hand-set flags, hand-computed cycle sums) is not the end state. Target ("stage 2"): plain C functions with typed parameters and return values; the adapters to still-translated code, the timing and the live-output masks are generated and checked; no cycle numbers or flags in human-written files.
- Evidence, one line each:
  - 71% of the flag bits written by eligible leaf functions are dead at their exit.
  - 340 of 683 eligible leaves have one constant cost.
  - Compiler-inserted counters plus a generated cost table reproduce the exact cost of 015FC8 and 01A7D2 on 200,000 states.
  - 015FC8 and 01A7D2 pass equality in stage-2 form with an adapter.
- Build order adopted from the review: (1) liveness at the exit in the leaf verifier; (2) liveness sound for indirect calls, live masks in trace-compare; (3) generated signatures and adapters for constant-cost leaves - the cheaper worker tier starts here; (4) counter-table costs for path-dependent leaves; (5) in parallel, an experiment on retiring the timing model; (6) call stubs and composition; (7) hardware behind a platform interface.
- Bulk production of stage-1 functions is STOPPED. The ten-function pilot on the cheaper tier ran in stage-1 form (pass 0021i, review 0009) and is finished.
- The examples in docs/notes/target_shape/ compile with the note's script, but that script and its include copy live under build/work/design-shape/ (not committed).

### Timing model: decided (no longer an open decision)

Exact during the migration, then a deliberate, documented retirement of the timing model once every function is converted (native code only at the end; the last step needs its own oracle, since it cannot be checked frame by frame against the reference). Decided by the coordinator on the owner's behalf on 2026-12-09 (Priorities, above). The retirement experiment (build order step 5) is deferred until the game is playable with sound and the pipeline is producing.

### Names and level data

- Names database after pass 0021h (commit 89cf118): `PASS: check-names vars=268 funcs=280 structs=11 fields=144 field_accessors=140 rom_symbols=20 aliases=2`; `PASS: check-names-superset committed=1998 defined=2333` (no identifier the committed sources use can disappear from names.h). ROM tables have names (db/names/rom.txt: addresses, sizes, evidence only); renames keep an alias.
- Level extractor committed (551af7b): `PASS: check-assets-levels levels=40 verified=37`. 40 stage descriptions; 37 reachable stages (0-36) verified for objects, layout and tile data against the translated loaders, level 0 also in the movie at frames 1720, 1750, 1800. Stages 37-39 have object lists (checked) but lie past the 37-entry bonus graphics table 001856B4, so nothing loads them and they have no layout or tile data. The check still ends PASS when its in-situ movie run is skipped or fails (it prints a line above the PASS).
- Known follow-ups: mk/assets.mk still names gen_000.c literally; the names tool has no command to change only an entry's evidence.

### Sound

- Module, replay check and wiring design committed (a4e3c6c): `PASS: check-sound replays=10 full + 4 to the bus-log cap + 30 through frame 170 (0 skipped), frames=64718 z80_writes=7032514 differing=0 ... hash=8f4516cbf7d28939` (logs/0021g-batch.log, also in the export). FM synthesis is sample-identical to the reference on 47 of 47 vectors (fad46fc).
- IN THE GAME since pass 0021j (9da312d): two configurations, sound (default) and z80-held (test option); see "SOUND IS IN" above.
- Known gaps: the oracle capture tool's 200,000-line bus-log cap (4 replays stop there); the power-on click is not modelled; libm in the FM tables (a risk for bit-equal browser builds); the browser build has no audio output yet; the timing lead with sound on (above).

### Worker tiers

A second worker tier is planned: one-function decompile tasks on a cheaper model (Haiku 5.5), about 8 at once, each verified in its own scratch directory without the shared build. MF2-MF5 are in and its brief is committed (docs/briefs/decompile-one-function.md); it starts with the ten-function pilot, still in stage-1 form, and the pilot is reviewed before scaling. In stage-2 form the tier starts at step 3 of the build order (above).

| batch | model | tasks issued | accepted first try | accepted after retry | rejected by verifier | rejected for readability | functions running in the game (total) | bytes (total) |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| earlier pilot (review 0005) | DeepSeek | 32 | 30 | not counted then | - | - | - | - |
| pilot 0021i (ten leaf functions, stage 1) | Haiku 5.5 | 12 (ten functions, two issued twice) | 8 | 2 | 0 | 0 | 15 (6 from this pilot) | 304 (154 from this pilot) |

Pilot 0021i in detail:
- Workers' side: 8 functions passed in their first task (7 on the very first verify run; 006474 after two failed runs, one readability rule and one real aliasing error it then fixed). 2 (008F32, 01045A) came back BLOCKED without forcing a pass and passed when re-issued with a clarified brief. Both BLOCKED cases came from the brief: it does not say how to find a name that is a layout field inside a named variable, and it reads as forbidding a direct assignment of a single flag where no helper expresses it.
- Integrator: the hidden-seed batch (200,000 states, second seed for the five with branches) accepted 10 of 10; rejected by the verifier 0, by readability 0, by the integrator's reading 0. Rejected by the whole-game checks 4: 00460A (check-hand, a VDP port store) and 0053FC, 006474, 004A6C (check-ref-pictures below the floors through their deferral set). Shipped 6.
- Review 0009 (docs/reviews/0009-haiku-pilot.md): 10 of 10 correct for the stated reason; ship 8, fix first 2 (006474 comment, 008F32 wrapper helper), reject 0; no gaming of the verifier.
- Tier verdict for the stage-2 form: YES WITH CONDITIONS: the signature is generated; every accessor exists before the task goes out; acceptance refuses wrapper helpers around `rd*`/`wr*` and local field offsets; start at 16 instructions with no loop or call.

### Integration passes

| pass | items accepted | items rejected | source |
|---|---:|---:|---|
| 0021a | 3 | 0 | logs/0021a-batch.log |
| 0021b | 8 | 0 | logs/0021b-batch.log |
| 0021c | 7 | 0 | logs/0021c-batch.log |
| 0021d | 4 commits in git (SDL test, movies, graphics extractors, Z80 differential test); no log | - | git log; its integrator died |
| 0021e | 9 | 1 | logs/0021e-batch.log |
| 0021f | 1 | 0 | logs/0021f-batch.log |
| 0021g | 8 (FM/PSG fixes, Z80 translator, sound module, names, leaf verifier with candidates and review 0006, verifier game side, hand-written function plumbing, dev memory cap and test list) | 0 | logs/0021g-batch.log; three integrators (two stopped by account errors) |
| 0021h | 6 (names tool, leaf verifier MF2-MF5, worklist split, briefs, level extractor, target-shape design and review 0008) | 0 | logs/0021h-batch.log |
| 0021i | 6 pilot functions, review 0009, `./play` launcher | 4 pilot functions (00460A, 0053FC, 006474, 004A6C) | logs/0021i-batch.log; first integrator stopped by the owner's pause |
| 0021j | 3 (sound in the game with its checks and docs, the check-play expectation, AGENTS.md rule 14) | 0 | logs/0021j-batch.log |
| 0021l | 3 (the clean-build fix: names.h rule and stricter asset/sound checks; check-clean-build with two authorised lines in mk/test.mk and dev; movies.md section 7) | 0 | logs/0021l-batch.log |
| 0021m | 13 (trap report and trap-to-db in 5 commits; the merge in 6: static indirect database and gate with review 0010, names correction, fixture change, coverage movies and long movies, timing-lead diagnosis, test list; the owner's round 1-1 movie; authorised list edits: check-trap-report, check-indirect-surface, check-timing-lead in the test list, five names heavy in dev, two floor lines) | 0 | logs/0021m-batch.log |
| 0021k | 2 (the platform task: exit reasons, Escape ignored, sessions, controller line, 45 virtual-controller cases, the 2729214 retry; three authorised check edits: sdl-input and session in the test list, check-session heavy, SDL audio check hides real input devices) | 0 | logs/0021k-batch.log |

### Next, in order

Now running (worktrees): the timing fix (game side and oracle side), leaf-verifier step 1, the level-end worker (it also delivered movies/play_bonus_treasure, the bonus area's treasure taken, in build/work/level-end-delivery/DELIVERY-1.md: not landed in 0021m, it was not in this pass's brief).

1. A: a movie that finishes 1-1 and plays 60 seconds of 1-2 in the z80-held configuration too (the sound one is landed).
2. Platform: the controller-only input rule (keyboard game keys and Return ignored once a pad has given input; `--keyboard-too`); the audio-stutter side file and moving session writes off the audio-critical path.
3. B: the timing fix (all rules together or none; held floors never drop; `check-timing-lead` to zero lead; a fresh review of the game side).
4. D: leaf-verifier step 1; then verifier must-fix items MF1 and MF6 of review 0006.
5. E: sound in the browser build.

Open items:
- `./dev check-callgraph-tables` (not in `./dev test`) fails on the new analysis: 40 errors listed and "... 384 more" in this pass (the merge worker counted 385), e.g. `004284 -> 0043EA call-table table=008F7C slot=22: slot holds E20170, edge says 0043EA` and `table has no usable encoding` for range/walk/list records callgraph.py cannot encode. Owner: callgraph.py or the analysis.
- The two object-script sites 055830/0559DC and site 05752A.
- FFAEEC is misnamed in the names database (it is the death handler's state).
- oracle/m68k.mk lacks a rule for m68kops.c (proposed line in the 0021l section above).
- The Steam-types-Return question needs the owner (now partly answered by the owner's report: pad A paused the game).
- No boss has been defeated in any movie.
- The timing-fix worktree (t3-e52a2b4f-...) predates the no-core-dump fix and still leaves cores from its check-play crash cases; rebase it onto main.

- Decompilation: no hand-written functions beyond the 15 in the hand-charged form until the timing fix and generated charges are in.

- Blocked: nothing.
- Uncommitted and why (git status --short at the end of pass 0021m, before this file's and the log's commits): only `?? candidates/fn_00460A/`, `?? candidates/fn_004A6C/`, `?? candidates/fn_0053FC/`, `?? candidates/fn_006474/` (the four rejected pilot candidates with their REJECTED.txt, left uncommitted by instruction until they are reworked). Worktrees (`git worktree list`): LANDED, the owner can remove them: t3-11264ca1-... (t3/merge-indirect-coverage-timing, the merge, landed 0021m), t3-7367c545-... (t3/static-indirect-target-surface, landed through the merge), t3-8930e842-... (t3/timing-lead-diagnosis, landed through the merge), t3-a20c765f-... (t3/fix-clean-build-generated-headers, landed 0021l). LIVE, keep: t3-67ef0ed3-... (t3/ristar-playthrough-trap-fixes: the coverage worktree, now the level-end worker's; holds movies/user_round1_clear.script.txt, the script the landed movie was generated from, and the not-yet-landed play_bonus_treasure), t3-e52a2b4f-... (t3/game-timing-lead-fix, the timing fix, in progress), t3-e43fc5af-... (t3/liveness-exit-masks-verifier, leaf-verifier step 1, in progress).
- Parked: further cycle-exact timing work against the reference emulator (docs/notes/frame_differences.md).
- To look at or listen to (under build/, not committed): build/sound/round1_long_2min.wav, build/sound/level1.wav (the game's own sound), build/ref-sound/level1/audio.wav (the reference emulator's), build/pictures/level1_side_by_side.mp4, build/pictures/level1_contact.png, build/assets/pcm/*.wav.

## In one screen

- Pass 0021n: the game (the exact build, the static translation) is frame-identical to the reference emulator in the sound configuration on every frame of every default movie (15 movies, 102,860 frames; true then, not since 0021p added play_round2_1, see the top part); a controller takes over from the keyboard once used; the round 2-1 flood-arena trap edge is in. The play-ahead movies typed on the pre-fix timing need re-typing (above). The older bullets below are from 0021m.
- Works: the game boots, renders, and runs all eight recorded input movies to the end, equal to the test rig and, on 6 of 8 movies, equal to the reference emulator on all but at most five frames (above).
- Fixed (0021m): the owner's stop after round 1-1 (a trap on the way into the bonus area, `0049B2 from 004982`); their play-through now continues through the round clear into round 1-2 (movies/user_round1_clear). The trap any player could hit by idling (03467C, about frame 20,040): FIXED (40,000 idle frames, no trap).
- New (0021m): when the game stops it writes a report and a replayable session; `./dev trap-to-db REPORT=...` turns the report into a database proposal.
- Trap surface (0021m, honest counts): proven=58 structural=594 observed_only=7 speculative=0 unknown=0. "Structural" for a player: an out-of-range index into one of about 575 jump or call tables would still trap.
- Works: all 5298 functions (321,016 code bytes) are translated ahead of time to C and compiled (`check-translate functions=5298`); 15 (304 bytes) are replaced by hand-written C that the leaf verifier accepted, 2 of them one-instruction stubs (above).
- Works: sound. The translated Z80 driver, FM, PSG and mixer run in the game with SDL audio (pass 0021j); 0 differing sound writes against the reference on three movies. Known open defect: with sound on, the game and the reference become different playthroughs from about frame 414 (above).
- Fixed (0021k): B on a Steam-mapped controller no longer quits (Escape does nothing). Confirmed by the owner on 2026-12-10: Steam's desktop layout still types keys for the pad (A paused the game); the controller-only input rule is the next platform task.
- Fixed (0021l): a fresh checkout builds with `./dev build` / `./play` (from nothing: about 1m50s, worker measurement), guarded by `check-clean-build`.
- Does not work yet: no person has confirmed key response, fullscreen or a controller in the real window; `./play` opens it from a bare shell (check-play on a headless compositor), but the window itself is checked by no machine (section 3).
- Try it: `./play` (it builds first if the tree is stale and may wait minutes for the heavy lock while agents work); fallback `WAYLAND_DISPLAY=wayland-1 ./play`. Without `./play`: `WAYLAND_DISPLAY=wayland-1 ./dev -- build/ristar --rom rom/ristar.md` (a bare `./dev -- build/ristar` from a terminal without DISPLAY or WAYLAND_DISPLAY fails with `SDL_Init failed: No available video device`).
- Try it, what `./play` prints at start (from check-play):
  ```
  Ristar keys: arrows = D-pad    A or Z = A    S or X = B    D or C = C    Return = Start
               F11 or Alt+Return = fullscreen    Ctrl+Q or closing the window = quit    Escape does nothing
  Controller:  D-pad or left stick = D-pad    X = A    A = B    B = C    Start = Start
               (SDL GameController button names; the first controller SDL maps is player 1)
  ristar: no controller seen by SDL (keyboard only)
  ristar: session: recording inputs to <repo>/build/sessions/20261210-035020-3186126.movie
  ```
  (or `ristar: controller: <name> (GameController mapping) is player 1`).
- Quit: Ctrl+Q or closing the window. Escape does nothing. The last line is the game's exit line, for example `ristar: exit: Ctrl+Q`.
- Sessions: every run's inputs are in build/sessions/ (newest 20 kept); replay one with `./dev -- build/ristar-headless --rom rom/ristar.md --movie build/sessions/<file>.movie`.
- Exit statuses: 0 deliberate (Ctrl+Q, window closed, `--frames` reached), 2 start-up failure, 3 trap, signals 128+n (130 SIGINT, 143 SIGTERM, 139 SIGSEGV with a core). Table: docs/notes/play.md.
- Being worked on next: the timing fix, the controller-only input rule, the audio-stutter log, leaf-verifier step 1 (above).

## 1. What this is

Ristar (USA, Europe, August 1994; Sega Genesis, 68000 + Z80) is translated ahead of time from machine code to C and compiled with clang.
In the decompiled build, translated functions are replaced one by one with readable hand-written C, each checked against the translated version; the exact build is the pure translation.
The game contains no interpreter of game code and no emulator core.

## 2. Headline

| metric | value | source |
|---|---|---|
| functions | 5145 total, 0 hand-decompiled, 5145 translated | logs/0019 (`worklist-summary`), logs/0020 (`check-translate`) |
| code bytes found | 311,540 total | logs/0019 (`worklist-summary`) |
| code bytes inside the ROM image | 311,266 | logs/0019 (`analyze`) |
| ROM size | 2,097,152 bytes | logs/0019 (`analyze`) |
| share of the ROM image that is code | 14.8 % | logs/0019 (`analyze`, `rom bytes percent`) |
| hand-written replacements outside the ROM image | 1: `ram_FFEA70` | logs/0019 (`worklist-summary`) |

`ram_FFEA70` is the 6-byte level-4 (horizontal interrupt) trampoline that the game builds in RAM at FFEA70 (docs/notes/ram_code.md).

The two code-byte totals differ because they count different ranges.  `analyze` walks the code map only over the ROM image size (tools/analyze.py), so it counts 311,266 bytes.  `worklist` sums the instruction bytes of every function, including the RAM segment at FF9000 (tools/worklist.py), so it counts 311,540.  The difference is 274 bytes.

The two function totals in the logs also differ.  The translate step of `./dev build` reports `functions: 5146`, `instructions: 105641` (logs/0019 and logs/0020).  `check-translate` reports `functions=5145`, `instructions=105570` (logs/0020).  The difference is the segment entry `fn_FF9000` and its 71 instructions (105,641 - 105,570 = 71); the 2,218-byte block and its ROM source are listed in `db/ramcode.txt`, and the entry rule is in docs/notes/first_boot.md.  The replacement wrapper `fn_FFEA70` is present in both runs because both pass `--replacements src/game/replacements.txt`.

The worklist rows above were last written to a log by logs/0019; logs/0020 contains no `worklist-summary` run.

## 3. Does it run?

Yes.  It boots, renders and runs both movies natively to the end.

- `./dev build` makes three binaries: `build/ristar` (SDL2), `build/ristar-headless` and `build/ristar-trace` (logs/0020).  The build has 0 compiler warnings (logs/0020, `warnings: 0`).
- Input movie `idle` (3000 frames, no input: boot, logos, title, attract demo; movies/idle.txt).  The native game is identical to the test rig, which is the oracle 68000 core running on our platform layer:
  - the instruction trace, including times, is identical for 34,126,904 instructions (logs/0020, `identical instructions=34126904 (time included)`);
  - all six frame columns (framebuffer, work RAM, VRAM, CRAM, VSRAM, VDP registers) are equal on 3000 of 3000 frames (logs/0020).
- Input movie `level1` (3600 frames, Start then move and jump; movies/level1.txt).  The game is identical to the rig for the whole movie:
  - the instruction trace is identical for 41,484,520 instructions, times included (logs/0020);
  - all six columns are equal on 3600 of 3600 frames (logs/0020).
- The old stop during frame 799 of `level1` is gone.  The level-6 handler at 004284 can defer the interrupted job: it copies the exception frame to RAM, rewrites the stacked PC to 006C6C, and the interrupted decompressor is resumed later through `jmp (a3)` at 006C8E (docs/notes/lockstep.md).  The analysis database lacked the two return targets (000508 and 006C6C) and 18 instruction boundaries of the decompressor that this resume can reach.  Two `db/entries.txt` lines and 18 `db/indirect.txt` edges were added: 3 targets were observed in the rig trace and 15 were inferred from the decompressor's instruction boundaries (logs/0019; docs/notes/lockstep.md).  `check-db` now reports `entries=22 edges=300` (logs/0019).
- Against the reference emulator's recording the native game has the same numbers as the rig: framebuffer 2593 of 3000 equal with the first difference at frame 413 for `idle`, and 2085 of 3600 with the first difference at frame 413 for `level1` (logs/0020; the full table is in section 7).
- Speed: 3000 frames in 5.245 s headless for `idle`, about 572 frames per second; 3600 frames in 6.001 s for `level1`, about 600 frames per second (logs/0020).
- The SDL binary, run with dummy video and audio drivers for 300 frames, produces the same hashes as the headless binary (logs/0018).  No repository file records a run of the SDL binary in a real window with a person watching.  The input mapping exists in `src/platform/backend_sdl.c`; no check exercises it in play.
- Sound: none (section 10).

So "playable" is not claimed.

## 4. Evidence and how to re-run it

| check command | what it proves | last result | log |
|---|---|---|---|
| `./dev test` | builds the game, then runs 19 checks (listed below) | `PASS: test 19 checks` | logs/0020 |
| `./dev check-decode` | our decoder agrees with the oracle disassembler on every encoding | `lines=131072 mismatches=0` | logs/0016 |
| `./dev difftest FAMILY=all CYCLES=1 ACCESS=1 ODD=1 IMASK=1` | every instruction family against the oracle 68000 core (table in section 5) | `PASS: difftest`, `total: cases=8700 failed=0` | logs/0020 |
| `./dev analyze` | static analysis over the ROM (section 6) | `PASS: analyze` | logs/0019 |
| `./dev check-translate` | translates, compiles and runs 43 program-level unit tests | `PASS: check-translate functions=5145 instructions=105570 untranslated=0` | logs/0020 |
| `./dev check-hand-helpers` | each `m68k_hand.h` helper equals the translator's emitted block | `PASS: check-hand-helpers cases=65 states=2000` | logs/0020 |
| `./dev check-game-objects` | every function symbol in the three binaries is defined by one of their 111 game objects | `PASS: check-game-objects binaries=3 objects=111 symbols=15647` | logs/0020 |
| `./dev check-game-objects-selftest` | the object check fails when it should | `PASS: check-game-objects-selftest`, 8 scenarios | logs/0018 |
| `./dev trace-compare MOVIE=idle FRAMES=3000 TRACE_CYCLES=1` | the game and the rig execute the same instructions at the same times | `trace: identical instructions=34126904 (time included)` | logs/0020 |
| `./dev trace-compare MOVIE=level1 FRAMES=3600 TRACE_CYCLES=1` | the same, over the whole level-1 movie | `trace: identical instructions=41484520 (time included)` | logs/0020 |
| `./dev check-trace-compare` | the trace comparison detects instruction, time and length differences | `PASS: check-trace-compare`, 6 cases | logs/0018 |
| `./dev rig-run` + `./dev compare-rig` | the rig against the reference emulator (section 7) | report only: `PASS: compare-rig (report only)` | logs/0018 |

The 19 checks of `./dev test`, in order (mk/test.mk): `check-analysis-unit`, `check-db`, `check-cycles`, `check-decode`, `check-difftest-selftest`, `check-difftest`, `check-platform-core`, `check-hand-helpers`, `check-platform-sched`, `check-platform-vdp-io`, `check-backend-sdl`, `check-vdp-render`, `check-ramcode`, `check-ram-trampoline`, `check-worklist`, `check-game-objects-selftest`, `check-game-objects`, `analyze`, `check-translate`. `check-line-redraw` (31 cases, 10 pairs, compared with the reference at test time) is in the `./dev test` list since round 2-1.

Unit tests: translator 43 (logs/0020, `unit tests: 43 passed`); runtime core 21 (logs/0018, the `ok` lines of `check-platform-core`; logs/0020 runs that check but does not count its lines, and review 0004 section 5 added new cases to it).

The full differential test also passes with the other random seeds 424242 (logs/0020), 7717, 31337 and 8675309 (logs/0018), each `total: cases=8700 failed=0`.

For `check-game-objects`, the 111 objects and 15,647 symbols are counted by `tools/check_game_objects.sh` from the same object lists the link rules use (mk/game.mk).  It allows only the C runtime stubs and the names the oracle harnesses share, and it fails when either allow-list is emptied: logs/0018 records both `GAME_CRT_SYMBOLS=` and `GAME_SHARED_SYMBOLS=` runs ending in `FAIL: check-game-objects`.

Notes added in batches 0021b and 0021c, one line each:

| note | what it holds |
|---|---|
| docs/notes/naming.md | name database design and evidence |
| docs/notes/data_formats.md | compressed asset formats, two decoders |
| docs/notes/assets_pcm.md | PCM sample table, WAV extraction |
| docs/notes/program_map.md | call graph and program map |
| docs/notes/sound_driver_68k.md | 68000 sound driver data formats |
| docs/hw/ym2612_spec.md | clean-room FM chip behaviour specification |
| docs/hw/psg_spec.md | PSG chip clean-room behaviour specification |
| docs/notes/ym_oracle.md | reference renderer with 53 vectors |
| docs/notes/licence_inventory.md | third-party licence evidence and gaps |
| docs/z80_translator.md | Z80 static translator: decoder, analysis, emitter, runtime |
| docs/notes/ref_sound_capture.md | reference sound capture: write counts, PSG use, hash proof |
| docs/notes/z80_oracle.md | reference Z80 core wrapper, single-step API, self-test |

## 5. Translator correctness per instruction family

| family | cases | failed |
|---|---|---|
| move | 2492 | 0 |
| arith | 2079 | 0 |
| flow | 608 | 0 |
| logic | 1262 | 0 |
| shift | 680 | 0 |
| bit | 546 | 0 |
| muldiv | 197 | 0 |
| bcd | 52 | 0 |
| system | 213 | 0 |
| misc | 571 | 0 |
| **total** | **8700** | **0** |

Source: logs/0020 (difftest `family` lines and `SUMMARY` lines).

Each case runs 64 random machine states against the oracle 68000 core and compares registers, flags, memory, cycle count, bus access order, odd byte addresses and interrupt mask (logs/0020, the `SUMMARY` lines with `states_per_case=64 cycles_checked=1 access_checked=1 odd_addresses=1 imask_varied=1`).  The `system` family reports `skipped_states=2006` in logs/0020 while the other families report 0.  The `system` family grew from 207 to 213 cases when the two `move usp` forms were translated instead of trapping (logs/0018; logs/0017, `move a6 to usp and back to a0`).  All 45,799 valid first opcode words have an emitter: `tools/difftest_gen.py --audit` reports `missing=0` for every family (docs/translator.md; logs/0017).

Data-dependent extra cycles reach the difftest through `pending`.  `TestFlow` in tools/m68k/emit.py does not override `add_extra_cycles`; it inherits `Flow.add_extra_cycles`, which emits `c->pending += (amount) * 7;` (tools/m68k/emit.py lines 71-72 and 105), so both paths charge the same way and the difftest passes (logs/0020).  docs/DESIGN.md line 59 says the same; its earlier text (that `TestFlow` adds them to `c->cycles`) was stale.

## 6. Static analysis

- 5145 functions, 73,612 instruction starts, 0 illegal instructions reached, 0 overlaps (logs/0019, analyze).
- The FF9000 RAM block is a translated segment: `db/ramcode.txt` lists a 2,218-byte block decompressed from ROM address 008A96.  A static transfer into another segment makes the target a function entry, which is how `fn_FF9000` exists (docs/notes/first_boot.md; the `segment crossing transfer is an entry` self-test in logs/0020).
- Jump tables: 610 sites, 593 recovered, 5086 entries, and 17 sites that cannot be recovered statically (logs/0019, analyze).  The 17 take their targets from RAM object pointers or computed registers; their observed edges are in `db/indirect.txt`, and a target that has not been seen traps loudly (docs/notes/jump_tables.md).
- Coverage of the reference runs: idle 4651 of 4651 executed instruction starts found; level1 9226 of 9226 (logs/0019, analyze).
- ROM bytes: code 311,266, vectors and header 512, unknown 1,785,374 (logs/0019, analyze).  "Unknown" means data, or code the analysis has not reached yet.
- The analysis database has 22 entries and 300 indirect edges (logs/0019, `check-db`).  The last two entries and 18 of the edges are the level-1 decompressor resume targets of section 3.

The analysis summary lines are cut before these rows in the recorded `analyze` output of logs/0020, so the numbers in this section are the last ones written to a log (logs/0019).

## 7. Platform layer against the reference emulator

The rig (`build/oracle/rig`) runs the oracle 68000 core on our platform layer.  The game runs the translated code on the same platform layer.  On the first 168 frames the rig equals the reference emulator in every compared column for both movies: `fb`, `ram`, `vram`, `cram`, `vsram` and `regs` each report `compared=168 equal=168` in `rig-level1-first168` and `rig-idle-first168` (logs/0017).

Totals over the whole movies (logs/0020; the same numbers were first recorded in logs/0018 and docs/notes/platform_fixes.md):

| column | level1, 3600 frames: equal | first difference | idle, 3000 frames: equal | first difference |
|---|---|---|---|---|
| framebuffer | 2085 | 413 | 2593 | 413 |
| work RAM | 209 | 168 | 488 | 168 |
| VRAM | 1580 | 181 | 2496 | 181 |
| CRAM | 3600 | - | 2958 | 2578 |
| VSRAM | 3599 | 796 | 2585 | 2577 |
| VDP registers | 3597 | 168 | 2999 | 168 |

The native game has the same numbers as the rig against the reference, for both movies: the comparison covers 3600 frames of `level1` and 3000 frames of `idle` (logs/0020).

### What the differing frames are

`level1` is not a timing offset: 1514 of its 1515 differing frames are pixel-identical to no reference frame anywhere in the movie, and each carries 1 to 536 different pixels of 71,680 (median 166), with CRAM equal on all 3600 frames and VSRAM on 3599, so neither palette nor scroll.  Those differences are local sprite content: a small flying creature one side draws and the other does not, plus a few sprite-edge and HUD pixels (docs/notes/frame_differences.md sections 2, 4 and 5).  `idle` is identical on 2593 of 3000 frames and differs on 407; part of that is a timing lead of our build, with 88 frames (2831-2918) pixel-identical to the reference 5 frames later and 1-3 frames of lead at 2576-2588, and the palette fade 2-5 frames ahead.  No differing picture is a wrong picture: no missing background, font or tile set, no wrong scroll of the level, no garbage (docs/notes/frame_differences.md section 7).

Measured causes of the remaining differences (docs/hw/timing_spec_2.md):

1. The first cause at frame 168 of `idle` is the FM chip's busy bit, which our platform never sets: the reference returns bit 7 of `0xA04000` as busy, the rig and game return `0x00`, and the poll at index 8706 accounts for 27,363 of the 27,447 mclk difference at the handler entry (docs/hw/timing_spec_2.md section 4.2).
2. Interrupt entry costs 50 to 59 CPU cycles (350 to 413 mclk) depending on the clock phase in the reference; this platform charges a fixed 44 (docs/hw/timing_spec_2.md section 1.2; `src/platform/m68k_rt.c` line 123; docs/notes/platform_fixes.md).
3. Two further differences: the reference ends a stalled FIFO data-port write one instruction cost after the slot, and 2,007 opcodes have different cycle counts between the reference and the oracle core the rig uses (docs/notes/platform_fixes.md; docs/hw/timing_spec_2.md section 2.8).
4. Section 5.3 of the note gives the order of fixes: the YM2612 busy bit, the interrupt entry cost, acceptance before refresh, the status read end time, divide and multiply costs in the oracle core and the translator together, then the delayed-raise path if it ever matters.
5. Work on the first two is in progress; no log records it yet (section 15).

## 8. Worker waves and process

Wave 1, instruction families: 7 work items - logic, shift, bit, bcd, muldiv, misc and system - were integrated in logs 0011-0015.  Each log records the family's difftest passing and a commit (logs/0011, 0012, 0013, 0015).  logs/0012 records `WAVE shift: ACCEPT`, `WAVE bit: ACCEPT`, `WAVE bcd: ACCEPT` and `WAVE muldiv: ACCEPT`; no log contains a `WAVE ...: REJECT` line.  The 300-state stress runs use seed 20261209 (logs/0012, 0013, 0015).

Later integration logs: 0017 rewrote ten platform functions from the behaviour specification and added the user stack pointer and reset state (logs/0017); 0018 brought the game into lockstep with the rig (logs/0018); 0019 added the two database entries and the 18 decompressor resume targets, so `level1` now runs to the end, and added the C stack probe (logs/0019); 0020 unwound waiting C frames whose 68000 return slot was popped, added `m68k_hand.h`, and fixed the C stack leak (logs/0020).

Hand-decompilation wave: not started.  0 functions are hand-decompiled (logs/0019, worklist-summary; no later worklist run is logged).  The per-function verifier does not exist: `docs/briefs/decompile-function.md` starts with "STATUS: not usable until tasks D2-D6 of docs/notes/verifier_design.md are done".  The design is docs/notes/verifier_design.md, adopted after review 0003 (section 9).  Its task list:

| task | state |
|---|---|
| D1, adopt the contract in docs | done: docs/notes/verifier_design.md, docs/DESIGN.md and the brief carry it (docs/notes/verifier_design.md section 7) |
| D2, `m68k_hand.h` helpers | done and committed in 27e9105 (logs/0020); `check-hand-helpers` passes with 65 cases and 2000 states per case (logs/0020).  The design text asks for 10,000 random states per case; the implemented check uses 2,000 (docs/notes/verifier_design.md section 7; logs/0020) |
| D3, record-all tree and static data | in progress |
| D4 to D7, deferral, fork verifier, coverage and integrator loop | not started |

The D3 and later states are supplied with this task; no repository file states them (section 15).

### Integration logs

| log | subject | last check the log ran | last line of the file |
|---|---|---|---|
| 0001 | oracle refemu | `PASS: 0001-oracle-refemu` | `PASS: 0001-oracle-refemu` |
| 0002 | Musashi, docs and the level1 movie | `PASS: level1-movie  (commit bbacdc1)` | `note: untracked, not part of this task's commit list: mk/ref.mk, tools/compare_runs.py, tools/diff_state.py, tools/frame_diff.py` |
| 0003 | compare tools | `FAIL: 0003-compare-tools check 4: fb first_diff=702, expected a frame between 400 and 500` | the same line |
| 0004 | compare tools and platform core | `PASS: platform-core` | `PASS: platform-core` |
| 0005 | analysis database | `PASS: 0005-db` | `PASS: 0005-db` |
| 0006 | difftest harness and hardware document | `PASS: hw-doc` | `Section B committed: "Document reference emulator timing and I/O behaviour used as platform specification"` |
| 0007 | VDP renderer | `PASS: design-doc (ENDS marker, 12 sections, +16/-0)` | `Observation (not a check failure): tests/platform/vdp_render_test.c line 222 accepts a PASS at >=90% exact states, and lines 199-206 compare each state against both frame s and s+1. The required summary here is exact=180/180 with total_diff_pixels=0, so the leniency was never used.` |
| 0008 | RAM code diagnosis | `PASS: 0008-ramcode-diag` | `PASS: 0008-ramcode-diag` |
| 0009 | platform and decoder | `PASS: db-check entries=0 edges=282 functions=0 ram=0` | `exit=0` |
| 0010 | cycle table | `PASS: check-difftest-selftest` | `exit=0` |
| 0011 | translator and analysis | `PASS: check-cycles` | `exit=0` |
| 0012 | instruction families and translator | `PASS: check-translate functions=5124 instructions=105566 untranslated=197` | `exit=0` |
| 0013 | rig and trace | `PASS: 0013-rig-trace` | `PASS: 0013-rig-trace` |
| 0014 | platform fixes | `PASS: compare rig-idle-first168` | `b10d830 Add misc data instruction family (movem, movep, link, unlk, swap, ext, exg, tas)` |
| 0015 | system family | `PASS: check-decode` | `?? src/platform/main.c` |
| 0016 | game build | `PASS: check-decode` | `NOTE: the after-status above was taken before this log file was committed. ...` (a five-line note; the last line of the file) |
| 0017 | clean rewrite and USP | `PASS: trace-compare` | `exit=0; the first difference does not exist at 3 frames: 24380 instructions are identical between game and rig.` |
| 0018 | lockstep | `PASS: compare sdl-vs-headless` | `exit=0` |
| 0019 | level1 to the end | `PASS: compare ref-level1` | `?? tests/hand/` |
| 0020 | C stack unwind | `PASS: check-hand-helpers cases=65 states=2000 seed=777001` | `(The only untracked path is this log; it is committed next as "Log integration checks 0020".)` |

Every cell was read from the named file in `logs/`.  The earlier version of this table quoted a `PASS:` line as the "last line"; most log files continue after their last check with `git status` output, a commit line or a note, so the table now gives both.  Log 0003 is the only log whose last check is a `FAIL`.  Logs 0019 and 0020 end with `git status` text; log 0020 also contains two `FAIL: check-translate-unit` lines, from the deliberate red runs that show the stack tests can fail (logs/0020, K3 and K3b).  Log 0016's last line is longer than the cell; the note says that its status snapshot was taken before the log was committed.

## 9. Reviews

Review 0001 covers the translator and the runtime core: docs/reviews/0001-translator-runtime.md, findings F1-F11.

| finding | description (from the review heading) | state |
|---|---|---|
| F1 | call does not continue at its return address (silent wrong code) | fixed in 9f9e17a; confirmed by review 0002 |
| F2 | game and rig disagree on the time at which an instruction's I/O happens | fixed in 9f9e17a for base costs; extra cycles were the exception, fixed as G4 |
| F3 | `./dev test` never runs the instruction difftests | fixed in 69d0776; `check-difftest` is in mk/test.mk and logs/0020 runs it |
| F4 | interrupt entry does not apply the resume rule | fixed in 9f9e17a; confirmed by review 0002 |
| F5 | unbounded C stack where tail calls are not guaranteed | fixed in 9f9e17a; confirmed by review 0002 |
| F6 | return PCs are not masked to 24 bits | fixed in 9f9e17a; confirmed by review 0002 |
| F7 | after interrupt entry, the game may sync before the handler's first instruction; the rig cannot | fixed by rule R2 in 789de97; test `irq-no-sync-before-first-handler-insn` (docs/notes/lockstep.md) |
| F8 | difftest blind spots that matter for I/O-heavy code | addressed by b0057fe and 56f59f2; the new harness options found a real bug: the bus order of long stores with predecrement |
| F9 | RAM segment guard is entry-only and costs a 2218-byte memcmp per call | open, recorded as a known limit |
| F10 | hand-written replacements have no cycle/sync contract | the contract is adopted in docs/notes/verifier_design.md section 2; no replacement uses it yet |
| F11 | "left supervisor mode" trap reports a stale address | fixed in 9f9e17a; confirmed by review 0002 |

Review 0002 covers the review-0001 fixes, the misc and system families, the uncommitted runtime changes and main: docs/reviews/0002-runtime-fixes-families-main.md, findings G1-G11.  It confirmed F1, F4, F5, F6 and F11 as correctly fixed, and F2 as fixed for base costs with G4 as the exception (same file, Verdict).  It read Musashi and `oracle/rig/main.c` and did not read the reference emulator's source (same file, Scope).  Nothing was built or run for it.

| finding | description (from the review heading) | state |
|---|---|---|
| G1 | after an interrupt handler returns, the interrupted instruction runs without a sync check | fixed in 789de97; test `irq-resync-after-handler` |
| G2 | a pending interrupt is not accepted when an SR write or RTE lowers the mask | fixed in 789de97; tests `irq-inside-move-to-sr`, `irq-inside-rte`, `irq-negative-cases` |
| G3 | F7 is still open: the game may sync before an interrupt handler's first instruction | fixed in 789de97; test `irq-no-sync-before-first-handler-insn` |
| G4 | MOVEM charges its per-register extra before its bus accesses | fixed in 789de97; test `movem-extra-cycles-are-pending` |
| G5 | RAM code entered through `jmp $9000.w` runs with PC $FFFF9000 in the rig and $00FF9000 in the game | fixed in 789de97; tests `segment-pc-high-explicit`, `segment-pc-high-inferred` |
| G6 | snapshots record a stale PC | fixed in 789de97; `m68k_sync` sets `c->pc`, and either movie's `regs` column is equal on every frame (logs/0020) |
| G7 | trace mode is accepted silently in the game, and interrupt entry does not clear it | fixed in 789de97; test `trace-mode-traps` |
| G8 | `check-game-objects` does not prove what it claims | fixed in 0c0007a; section 4 describes the current proof and its 8-scenario self-test |
| G9 | `m68k_trap_unknown` writes `build/run/unknown_targets.txt` by default | fixed in 789de97; test `unknown-log-opt-in` |
| G10 | bus-access differences from the real 68000 that the rig shares | documented in docs/translator.md section 10 |
| G11 | small items in the uncommitted changes | fixed in 789de97; tests `reset`, `irq-far-event-keeps-cycle-end`, and `check-ram-trampoline` now passes (logs/0017) |

Review 0003 covers the per-function verifier design: docs/reviews/0003-verifier-design.md, findings V1-V15.  It rejected the first design, which kept the translation's per-instruction `INSN` sequence: that rule forces every intermediate register and flag value into a replacement, and it compares less than the whole-game trace does (V1, V2).  The replacement design is a sync-point contract: a replacement declares the instruction addresses where it synchronises, the rig and the verifier defer every other address of that function, and the verifier compares two forked children at the declared points (docs/notes/verifier_design.md section 3 and section 4).  Other findings: a lumped charge moves the refresh deadline (V3), RAM must be compared at every sync point because DMA reads it mid-frame (V4), instruction coverage misses branch directions so the gate is edge coverage with perturbed entry states (V5-V6), capture files and a sampler do not scale (V7), the record-all tree must come from the same translate run (V8), the end of a call is not the C return (V9), helpers are needed (V10), a RAM read must not move across a sync point (V11), the task list must be split (V12), the worker-visible seed must be complemented by a hidden one (V13), addresses are 6 digits (V14), and SR writers, RTE, RTR, TRAP and STOP are excluded from the first hundred (V15).  Task states are in section 8.

Review 0004 covers the C stack: docs/reviews/0004-c-stack-unwind.md.  It gives the rule that bounds the stack (section 1), the cooperative unwind without `setjmp`/`longjmp` (section 2), and ten risks (section 6).  The rule: a waiting C frame remembers the 68000 address of its return slot; when `(c->a[7] & 0xFFFFFF) > (slot & 0xFFFFFF)` the 68000 abandoned that return address, so the frame returns without touching any CPU field, the bus, `pending` or the trace.  The rule is implemented in ed3c96c (logs/0020) and measured in docs/notes/c_stack_depth.md.  Before that commit the level-1 run leaked: the frame-end depth reached 36,152 bytes and each of the 102 level-change events added 352 bytes (docs/notes/c_stack_depth.md section 3).  After it the frame-end depth is 248 bytes on both movies, the maximum is 1,128 bytes on `level1` and 1,112 on `idle`, and two soak tests of 100,000 abandoned frames keep a constant depth (docs/notes/c_stack_depth.md section 3; logs/0020, K7).  The soak tests fail again when either half of the rule is removed (logs/0020, K3 and K3b).

All four reviews were written by Claude Opus 5.5 as the task notes say; only review 0003 names its reviewer in the file (docs/reviews/0003-verifier-design.md, line 3).

The test names in the G table are the `ok` lines of `check-platform-core` and `check-translate` in logs/0020 and logs/0018; docs/notes/lockstep.md maps the fixes to them.

The commits are named in logs/0016 (`git log --oneline`): 9f9e17a "Fix review 0001 findings: call continuation, deferred cycle charge, interrupt resume, guaranteed tail calls, 24-bit addresses, trap address"; b0057fe "Difftest: optional checks of bus access order, odd byte addresses and varying interrupt mask"; 56f59f2 "Fix bus order of long stores with predecrement (move.l, movem.l): low word first, as the 68000 does".  The commits 69d0776, 789de97 and 0c0007a appear in the `git log --oneline` output at the top of logs/0019.  The commits of this period are in logs/0020: ed3c96c (the unwind rule), 27e9105 (`m68k_hand.h`) and f02d19f (docs).

## 10. Not done / known limits

- No sound.
  - The Z80 program is a 732-byte sample player; with its 4,991 bytes of data it is a 5,723-byte image copied raw from the ROM once (docs/notes/z80_driver.md section 1).
  - The music is sequenced by 68000 code that is already translated (docs/notes/z80_driver.md section 2), but most FM chip writes come from the Z80 sample player: 333,680 of 359,622 YM writes on `idle` and 564,830 of 587,232 on `level1`, and the translated 68000 code writes the rest, 25,942 and 22,402 (docs/notes/ref_sound_capture.md sections 2 and 4).
  - The PSG is used as well: 4,415 PSG writes on `idle` and 8,517 on `level1`, all from the 68000, on the tone, volume and noise registers, starting with a four-channel mute at frame 3 (docs/notes/ref_sound_capture.md section 4).
  - The platform drops every one of those writes and has no YM2612 model, so the FM side is silent (docs/notes/z80_driver.md sections 2 and 6).
  - Synthesis is the main missing piece; the note proposes a shared YM2612 register file, the driver as a polled task, and then synthesis (docs/notes/z80_driver.md sections 6 and 8).
  - The licence statements in that note are from memory and unverified (docs/notes/z80_driver.md section 7; section 15).
- The SDL2 backend (window, keyboard and controller mapping) exists and passes its unit check (`check-backend-sdl` in mk/test.mk).  It has only been run with SDL's dummy video and audio drivers (logs/0018); no repository file records a run in a real window, and no check exercises the input mapping in play.
- The browser build has no code in the repository yet; its first step is in progress (section 11).
- The renderer is only compared with the reference on the states of the two movies (180 states, `exact=180/180`, logs/0018); screens or VDP modes those frames do not reach have no comparison. In this pass the VDP render check has a stored floor file and a control: `PASS: check-vdp-render exact=180/180 floor=180` and `PASS: check-vdp-render-control cases=3`.
- In video Mode 4 the H counter reads 0 (docs/hw/platform_spec.md section 7.4); the comparison logs do not mention Mode 4.
- `trap #1` at four addresses (`0x0425DA`, `0x03E484`, `0x03E746`, `0x03E9CA`), and `stop`, `reset` and `illegal`, trap by design.  The four trap instructions were never executed in the reference runs (docs/translator.md; `build/gen/used_ops.txt` reports `trap 4 0`).
- CLR's read-before-write is not checked by the oracle harness: the oracle core only writes, a real 68000 reads the destination first (oracle/difftest/selftest_cases.c).
- The RAM segment guard is entry-only and costs a 2,218-byte `memcmp` per call (review 0001, F9).
- 17 indirect sites cannot be recovered statically, and the resume targets of the level-1 decompressor include 15 inferred addresses (sections 3 and 6).
- One abandoned-return shape is not bounded by the unwind rule: a callee that drops its return address and jumps into code that never returns leaves the frames below alive.  Detection happens only when a frame regains control.  It does not occur measurably in either movie (docs/reviews/0004-c-stack-unwind.md, risk 5; docs/notes/c_stack_depth.md section 4).
- Differences between this platform and the reference emulator remain (section 7): the YM2612 busy bit, interrupt entry cost, FIFO stall exit time and 2,007 differing opcode costs.
- Coverage of the two movies is thin: per docs/notes/program_map.md the two movies execute 336 (idle) and 731 (level1) of 5145 functions.
- 0 functions are hand-decompiled, and the verifier tasks D3-D7 are not done (section 8).
- After frame 600 of a movie, only the picture is compared with the reference. A defect that changes sound, RAM or video memory but not the picture is not seen by any check, old or new, and neither is a defect in platform code that the comparison rig shares with the game. Review 0018 planted three such defects and none was caught: a wrong PSG noise channel, one flipped RAM bit at frame 1500, and a held bus poll (its cases P4, P5, P8; local/deliveries/test-speed/REVIEW-0018.md). Planned: state comparison against the reference beyond frame 600 on the whole corpus, and the audio sample-stream comparison. The three planted cases are to be kept as fixtures, so that the day the blind spot closes can be shown.
- check-game-sound, until pass 0021q: the check ignored its job runner's exit status, so a run in which one movie's comparison died printed PASS for three movies having compared two (found by the integrity audit, reproduced by review 0018 and by the fix's control). A PASS of this check from before 0021q is trustworthy only where the line shows writes=1142985 for the three movies. In this pass the check has a control that fails on a killed job and on an empty list: `PASS: check-game-sound-control killed_job=fail empty_list=fail clean=pass`.
- The sampled picture check is a smoke test (the fixed core plus a small seeded sample drawn only from windows outside the core), not a statistical guard; the guard is the whole corpus (`./dev suites-record WHOLE_CORPUS=1` or `./dev check-ref-pictures-corpus`) at every landing plus soak. `pictures` is the core-selection check only and replays no frame; the core parts and the sample are in the `exact` and `exact-smoke-*` suites. With the sample budget of 12,000 frames the planner prints each sampled window's replay probability over 200 seeds.

## 11. Tracked goals

(a) Native playable game: SDL2 window, input, sound.  The game boots, renders and runs both movies (section 3); sound, a person-checked window run and play testing are missing.  The sound work is specified in docs/notes/z80_driver.md: a YM2612 register file reachable from both CPUs, the driver as a polled task, and synthesis.  Its section 7 licence table is written from memory and is not verified.

(b) Browser build: the same C game compiled to WebAssembly with Emscripten and its SDL port.  No interpreter.  The game-links-no-oracle check applies to the wasm build too.  The frame loop returns to the browser once per frame; no blocking sleeps or file-system assumptions in game or shared platform code.  The user picks their own ROM file in the page.  The wasm bundle is never committed.  Planned command `./dev web`, with a node smoke test that compares a frame hash with the native headless build.  Guaranteed tail calls need the compiler flag `-mtail-call` (docs/reviews/0001-translator-runtime.md, F5; docs/reviews/0002-runtime-fixes-families-main.md, section E).  Review 0002 advises that Emscripten's Asyncify transform is unlikely to work with guaranteed tail calls, and recommends JSPI (or, as a fallback, a Web Worker that blocks in the frame-pacing function and posts frames to the main thread).  The native stack is now measured: frame-end depth 248 bytes and a maximum of 1,128 bytes on `level1` (1,112 on `idle`) (docs/notes/c_stack_depth.md section 3); the note says a 64 KiB `-sSTACK_SIZE` leaves a wide margin.  The first step (an Emscripten toolchain and a WebAssembly headless smoke test in node) is in progress and nothing is committed; no repository file records it.  The start condition, "the native game boots and renders", is met.

(c) Hand-decompile functions one by one, each checked against its translated version.  The design is adopted (docs/notes/verifier_design.md); D1 and D2 are done, D3 is in progress and D4-D7 are not started (section 8).

## 12. Licences

| component | licence | where used | in a game binary? |
|---|---|---|---|
| Genesis Plus GX (libretro fork, rev `099c962e`) | custom: non-commercial use, source publication on modification | oracle only: `build/oracle/refemu`, tests and comparison | no |
| Musashi 68000 core (4.60, rev `313ebf1b`) | MIT-style permissive (header of each source file) | oracle only: difftests, the rig, the disassembler and cycle dumps | no |
| `oracle/m68k/` (project copy of `m68kconf.h` and three tool sources) | Musashi header; the header says version 3.32 | oracle only | no |
| SDL2 (as `sdl2-compat` 2.32.74) | zlib-style | `build/ristar` at run time; dynamically linked, no source compiled in | yes, dynamically |
| SDL3 (3.4.20, behind sdl2-compat) | zlib, per upstream; no licence text installed | loaded at run time by `build/ristar` | at run time only |
| clang / LLVM 21.1.8 | Apache-2.0 with LLVM exception | build tool | no; the runtime archive contributes no symbol |
| glibc 2.44-57 | LGPL-2.1-or-later | runtime of all three binaries | yes, dynamically |
| Python 3.14.10 | PSF-2.0 | `tools/*.py` | no |
| Pillow 13.0.0 | MIT-CMU | `tools/frame_diff.py`, `tools/sheet.py` | no |
| numpy 2.5.4 | BSD-3-Clause AND 0BSD AND MIT AND Zlib AND CC0-1.0 | `tools/frame_diff.py`, `tools/sheet.py` | no |
| GNU Make 4.4.1 | GPL-3.0-or-later | build tool | no |
| pkg-config 0.29.2 | GPL-2.0-or-later | build tool (SDL2 flags) | no |

The table summarises docs/notes/third_party_licences.md, which gives the version, store path, licence text location and evidence for each row.  That note also lists the third-party components inside the Genesis Plus GX tree, all oracle only: `z80.c` (freeware, non-commercial), `ym3438.c` (LGPL-2.1), `opll.c` (non-commercial, no sale), `md_ntsc.c` (LGPL-2.1), `blip_buf.c` (no licence statement in that tree) and `ym2413.c` (copyright line only).  Its open questions are: no licence text installed for SDL3, clang/LLVM, glibc, GNU Make or pkg-config; no licence grant found for `blip_buf` or `ym2413`; `oracle/m68k/m68kconf.h` says Musashi 3.32 while the built core is 4.60, and its edit history is not recorded; the Musashi revision is pinned only in `flake.lock`; it is unknown whether `ym2413.o` contributes code under the configured build; and the repository has no SPDX file.

For a future YM2612, docs/notes/z80_driver.md section 7 lists these options with licences "as I recall": ymfm (BSD-3-Clause), Nuked-OPN2 (LGPL-2.1), MAME `ym2612` (MAME licence), the Genesis Plus GX core (non-commercial, unusable in the game), BlastEm and Exodus (GPL, unusable), and an own implementation; it also mentions the PSG (SN76489), which this game does use: the reference sound capture counts 4,415 PSG writes on `idle` and 8,517 on `level1`, all from the 68000 (docs/notes/ref_sound_capture.md section 4).  Those licence statements were not checked against the packages (docs/notes/z80_driver.md section 7; section 15).

The platform-layer audit history:

- The first audit (docs/notes/licence_audit.md) covered the 108 functions of `src/platform` and classed 77 as the project's own, 28 as similar in structure and 3 as transcribed from the reference (`vdp_dma_update`, `vdp_read_status`, `fifo_schedule_write`), plus two copied tables (`fifo_timing_h32`, `fifo_timing_h40`).  `hint_tick` and `io_reset` were also on the required rewrite list; `hcounter_h40`, `vdp_read_hv` and `pad_read` were recommended.  All of them were deleted and rewritten from the behaviour specification in docs/hw/platform_spec.md (docs/notes/licence_audit_recheck.md).
- The second audit (docs/notes/licence_audit_recheck.md) still found `vdp_dma_update` transcribed in substance and three items similar (`fifo_schedule_write`, `vdp_read_hv`, `hint_tick`).  They were restructured.
- The third audit (docs/notes/licence_audit_recheck2.md) ends with "Nothing left to rewrite."

Three points about the history:

1. Commits before 044e741 still contain the earlier versions of the rewritten functions and tables.  The repository was published on 2026-12-21 with its history as it is; `THIRD_PARTY.md` states which licence those versions are under and `LICENSES/Genesis-Plus-GX.txt` carries its notice.
2. The first audit classed 28 functions as similar.  Three of them were rewritten in the first round (`io_reset` and `pad_read` are own code; `hint_tick` changed form), which leaves 25, and the second audit gives a one-line judgement for each (docs/notes/licence_audit_recheck.md, "The SIMILAR functions of the first audit that were not rewritten").  In that table one row is judged **not acceptable**: row 10, `vdp_read_hv` (its 17-bit latch sentinel `0x10000` and its read shape are reference-specific).  Row 9, `hcounter_h40`, is recorded as already own code.  The other 23 rows are left alone as acceptable, each with a one-line reason.  `vdp_read_hv` was rewritten in the second round and the third audit classes it as own code, so the number of rows strictly left as they were is 24.
3. Process notes, supplied with this task and not recorded in a repository file (section 15): before rule 11 existed, three workers read permissively licensed Musashi sources - the `m68k_reset` author, the system-family author and the predecrement-store fix author.  None of them edited `src/platform` video or I/O code.  The round-2 rewrite worker's repository-wide grep printed an audit note before it narrowed its search.  Rule 11 now forbids reading the reference source for anyone who writes `src/platform`.

The commit ids 213141b (first rewrite) and 044e741 (second restructure) appear in the `git log --oneline` output at the top of logs/0019.

## 13. Conservative decisions taken without asking

- The licence rewrite of the platform functions and tables listed in section 12.
- Three licence audits and two rewrite rounds, rather than keeping code judged similar.
- The game ships silent rather than use a third-party sound core.
- An unknown indirect jump target traps instead of falling back to any interpreter.
- The browser build is scheduled after the native game boots and renders.
- No worker brief for hand-decompilation goes out before the deferral gate (D4) and the verifier self-test (D5) pass (docs/notes/verifier_design.md section 7).

## 14. Where things are

- `tools/` - translator, decoder, cycle table, static analysis, difftest generator, work list, RAM code decompressor.
- `src/platform/` - hand-written port layer: CPU state and runtime, bus, scheduler, VDP, I/O, host backends; `m68k_hand.h` holds the helpers for hand-written replacements.
- `src/game/` - hand-written replacement functions (`replacements.txt` lists them).
- `build/gen/` - generated C, a build product, never committed.
- `oracle/` - test-only reference emulator, 68000 core, difftests and rig.
- `db/` - analysis database: entries, indirect edges, names, claims, and the RAM code block list (`ramcode.txt`).
- `tests/` - check drivers, including `tests/hand/`; `movies/` - input movies.
- `logs/` - check logs written by integrator tasks.
- `docs/briefs/` - task templates; `docs/notes/` - measurements and first reports; `docs/hw/` - hardware behaviour specifications; `docs/reviews/` - design reviews.

## 15. Unverified

- The commit id `1477ea6` ("Log integration checks 0020"): no repository file records it yet, because it is the newest integration commit.  It was supplied with the task and is the state every other line describes.  Its three predecessors (ed3c96c, 27e9105, f02d19f) appear in the commit section of logs/0020, so only `1477ea6` itself lacks a file.
- The differential-test seed 5551212: no file in the repository contains it.  The other four seeds are in logs/0020 (424242) and logs/0018 (7717, 31337, 8675309).
- The verifier task states D3 (in progress) and D4-D7 (not started): supplied with this task; no repository file records D3's progress.  docs/notes/verifier_design.md section 7 now records D2's completion in 27e9105 and D3 as in progress.
- The browser first step (an Emscripten toolchain and a WebAssembly headless smoke test in node): supplied with the task; no repository file records it, and nothing is committed.
- Work in progress on the first two timing rules of docs/hw/timing_spec_2.md (the YM2612 busy bit and interrupt entry cost): supplied with the task; no log or note records it.
- The three licence disclosures and the round-2 worker's grep (section 12): supplied with the task; no repository file records them.
- Reviews 0001, 0002 and 0004 were written by Claude Opus 5.5: supplied with the task; only review 0003 names its reviewer in the file.
- "144 measured vectors" for docs/hw/platform_spec.md: no file in the repository gives that count.  The specification has numbered test vectors in sections 2.7, 3.4, 4.8, 5.3, 6.6 and 7.5, but it does not state a total.
- Divide instruction timing as a cause of the remaining difference from the reference emulator: docs/hw/timing_spec_2.md section 6 says the dynamic use of DIVU/DIVS/MULU/MULS was not established, and section 2.8 gives the measured per-opcode differences instead.
- "No movie uses Mode 4": no repository file states the VDP mode a movie reaches.  The Mode 4 behaviour itself is in docs/hw/platform_spec.md section 7.4.
- The four `trap #1` addresses: they appear only in generated C (`build/gen/gen_003.c`, `build/gen/gen_028.c`), which is not committed.  The committed docs/translator.md says "four `trap #n`" without addresses, and `build/gen/used_ops.txt` gives the count 4 with 0 executions.
- The wave-1 workers' model ("DeepSeek V4.1 Flash"): no file names it.  Explicit `WAVE ...: ACCEPT` lines exist only for shift, bit, bcd and muldiv (logs/0012); the other three items are accepted only in the sense that their checks pass and they were committed.
