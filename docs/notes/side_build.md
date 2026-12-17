# The side build: the exact and decompiled builds

## The two builds

- **Exact build** (`build/ristar`, `build/ristar-headless`, `build/ristar-trace`,
  `build/ristar-trace-defer`): the pure translation, with no hand-written game function.
  `./dev build` builds it (`mk/game.mk:204-209`). The exact translation calls
  `tools/translate.py` with `--replacements src/game/replacements.txt --no-hand`
  (`mk/translate.mk:15-17`); `--no-hand` drops the three-field accepted replacement
  lines when the file is read (`tools/translate.py:78,96,593,608,656`), so the exact
  generated C has translated bodies only. The exact game source list is
  `GAME_GAME_SRCS := src/game/ram_trampoline.c` (`mk/game.mk:31`), and
  `GAME_HAND_SRCS` is not in the exact object lists (`mk/game.mk:23-31,45-66`).
- **Decompiled build** (`build/ristar-decomp`, `build/ristar-decomp-headless`,
  `build/ristar-decomp-trace`, `build/ristar-decomp-trace-defer`): the translation with
  the accepted hand-written functions from `src/game/replacements.txt` and
  `src/game/hand/fn_XXXXXX/`. `./dev decomp` builds it (`mk/decomp.mk:137-144`). Its
  translation uses the full `src/game/replacements.txt` and its own tree
  `build/gen-decomp/` (`mk/decomp.mk:52-58`); its objects go to `build/decomp-obj/`
  and `build/decomp-obj-trace/` (`mk/decomp.mk:11-12,24-44`), and the hand sources are
  added to its game object lists (`mk/decomp.mk:26,36`). The translator keeps a
  replaced function's translated body as `orig_XXXXXX` and emits `fn_XXXXXX` as a
  `musttail` wrapper calling `hand_XXXXXX` (`tools/m68k/program.py:284,401-409`).
- **Where a newly accepted hand function goes:** into the decompiled build only.
  Acceptance writes `src/game/hand/fn_XXXXXX/fn_XXXXXX.c` and its `accepted.txt`, and
  adds or updates the three-field line in `src/game/replacements.txt`
  (`tools/hand_accept.py` accept; `docs/briefs/integrate-candidates.md`, section 4).
  `GAME_HAND_SRCS` comes from `tools/hand_accept.py list` (`mk/game.mk:23-31`) and is
  linked by `mk/decomp.mk:26,36` only; the exact build links none of it. The
  `check-shipped` stamp is a prerequisite of the decompiled objects and binaries only
  (`mk/game.mk:166-173`; `mk/decomp.mk:63,68,82,86,118-133`).

## What the player runs

- `./play` sets `game="$root/build/ristar"` (`play:7`) and starts that binary through
  `./dev --` (`play:227-234`; the staleness test also asks for `build/ristar`,
  `play:33-37`).
- The browser build takes `WEB_SRCS := $(GAME_SHARED_SRCS) $(GAME_GAME_SRCS) $(WEB_BACKEND_SRC)`
  and `WEB_BROWSER_SRCS := $(GAME_SHARED_SRCS) $(GAME_GAME_SRCS) $(WEB_BROWSER_BACKEND_SRC)`
  (`mk/web.mk:29,34`), so it contains no hand-written game source either.
- The owner-facing sentence is: **"./play and the browser build run the pure
  translation: no hand-written game function is in `build/ristar` or in the web
  bundle"** (quoted from `local/deliveries/side-build/SIDE-BUILD-T2-1.md:316-319`).
  Three checks guard it:
  - `check-play-exact` (`mk/decomp.mk:162-163`,
    `tests/play/check_play_exact.py:2-7,92-147`): every game path assignment and start
    command in `play` names `build/ristar`, no guard string is in `play`, `flake.nix`,
    `mk/web.mk` or `tools/web_serve.py`, and `build/ristar.objs` holds no hand object;
    its two controls fail on a scratch `play` naming `build/ristar-decomp` and on one
    with a fallback binary.
  - `check-web-exact` (`mk/web.mk:130-134`, `tests/web/check_web_exact.py:2-6,19-34,61-72,75-125`):
    every web link record (`build/web/ristar-headless.js.objs`,
    `build/web/ristar-web.js.objs`; `mk/web.mk:37-49,70-76`) exists and holds no guard
    string, and no path under `build/web/` has a guard string in its name; its control
    fails on a web record with a hand object added and on a missing web record.
  - `check-decomp-build`'s exact-role part
    (`tests/build/check_decomp_build.py:20-32,204-235,304-333`): each of the four
    exact link records holds no guard string and no hand object, each exact binary
    defines no `hand_` or `orig_` symbol, and each decompiled object count equals its
    exact object count plus the accepted function count. Its controls include
    `decomp-in-exact-role`, `exact-hand-object-added` and `missing-exact-record`
    (`tests/build/check_decomp_build.py:437-464`).

## Which checks compare what

- `check-decomp-build` (`mk/decomp.mk:150-151`) checks both roles from the link
  records, dependency files, object paths and defined symbols, and calls
  `tools/check_game_objects.sh` on the four decompiled binaries
  (`tests/build/check_decomp_build.py:163-279,304-333`). Its output line is
  `PASS: check-decomp-build accepted=... exact_hand_symbols=0 ...`
  (`tests/build/check_decomp_build.py:534-542`; T2 note
  `local/deliveries/side-build/SIDE-BUILD-T2-1.md:261-264`).
- `check-decomp-build-control` (`mk/decomp.mk:153-154`,
  `tests/build/check_decomp_build.py:342-521`) runs the same scan on scratch inputs
  and requires the nine bad cases to fail, including `exact-objects-in-decomp-role`.
- `check-decomp-control` (`mk/decomp.mk:156-157`,
  `tests/build/check_decomp_control.py:1-214`) plants the fixture
  `tests/build/fixtures/plant_fn_0044AE.patch` in a scratch copy of the hand source,
  compiles it with the decompiled flags through `mk/decomp.mk:146-148`, links a scratch
  headless binary from `build/ristar-decomp-headless.objs` with that one object
  replaced, and requires the unplanted run to complete, the planted run to exit 3 with
  `UNKNOWN TARGET` naming `FFFFFF`, and the exact records to hold no hand object.
- `check-exact-pure` (`mk/decomp.mk:159-160`,
  `tests/build/check_exact_pure.py:1-202`) copies the tracked and new-uncommitted files
  without `src/game/hand/` and with the three-field lines removed, builds the exact
  build from nothing in the copy, and requires the generated files and four binaries
  to be byte-identical to the checkout's, with no guard-string path in the copy's
  `build/` outside `build/work/`.
- `check-play-exact`, `check-web-exact` and its control are described above.
- `check-hand` (`mk/hand.mk:37-43`, `tests/verify/check_hand.py:2-25,46-52,194-217,220-235,305-332,350-365`)
  compares `build/ristar-decomp-headless` against `build/ristar-headless` on the
  planned prefixes, checks the leaf verifier on every shipped directory, checks both
  deferral-set copies (`build/gen-decomp/deferred.txt` and `build/gen/deferred.txt`),
  runs the rig trace-compare with `TRACE_GAME=build/ristar-decomp-trace-defer`, and
  takes execution counts on both trace builds. `check-hand` depends on `decomp`
  (`mk/hand.mk:37`); `check-hand-corpus` in `soak` runs every movie whole
  (`mk/hand.mk:45-46`). The planner's `cover` command reads
  `build/gen-decomp/functions.json` (`tools/segment_coverage.py:55-56,477-479`).
- `check-deferral-empty` (`mk/timing_lead.mk:28-39`) reads
  `build/gen-decomp/deferred.txt` (`mk/timing_lead.mk:30,33-34`), is in suite
  `decomp-hand` and not `fast` (`tests/infra/checks.txt:95`). **The
  decompiled-equals-exact comparison holds only while this guard passes**, because
  nothing applies a deferral set to the exact build any more (T2 note
  `local/deliveries/side-build/SIDE-BUILD-T2-1.md:202-204`; `check-hand` compares the
  exact and decompiled headless runs at `tests/verify/check_hand.py:194-217,316-322`).
- The `check-shipped` stamp runs `tools/hand_accept.py check-shipped` and gates the
  decompiled targets only (`mk/game.mk:166-173`).

## What `check-decomp-build` can and cannot see

`check-decomp-build` reads the text link records `<binary>.objs` and the symbols of
the binaries with `nm` (`tests/build/check_decomp_build.py:91-112,148-235`). The
records are rewritten by make at parse time from the link rules (`mk/game.mk:83-101`,
`mk/web.mk:37-49`), so a record edited by hand is repaired before the check reads it:
attacks A1-A5 on the T1 check were repaired and relinked by make before the check
ran (`local/deliveries/side-build/SIDE-BUILD-T1-1-ACCEPT.md:165-203`). A binary
relinked by hand from exact objects while the record still named the decompiled
objects did pass the T1 check (attack A6, `SIDE-BUILD-T1-1-ACCEPT.md:205-221`):
the T1 check could not prove the binary was built from the recorded objects. Since
T2, that binary is refused by the symbol test: a decompiled binary must define
`hand_XXXXXX`, `orig_XXXXXX` and `fn_XXXXXX` for every accepted function
(`tests/build/check_decomp_build.py:189-200`), an exact binary must define no
`hand_`/`orig_` symbol (`:225-234`), and control case `exact-objects-in-decomp-role`
(`tests/build/check_decomp_build.py:466-487`) requires a binary linked from the exact headless record's objects in a
decompiled role to fail (`SIDE-BUILD-T2-1.md:233-252`, "Addition A").

## Measured costs

Sources: `local/deliveries/side-build/SIDE-BUILD-T1-1.md` (T1),
`local/deliveries/side-build/SIDE-BUILD-T2-1.md` (T2), and
`local/deliveries/side-build/T2-CHECK-HAND-TIME-1.md` (T2 time).

| item | measured seconds | source |
|---|---|---|
| exact build from nothing | 120 s (T1; 118 s final in T2) | T1 note `:190-192`; T2 note `:141` |
| decompiled build from nothing | 140 s (T1; 120 s after the exact build in T2) | T1 note `:187-189`; T2 note `:335` |
| decompiled translation alone | 4.24 s (4.33 s after the exact build) | T1 note `:183-186` |
| `check-decomp-build` alone | 4 s (T1); 5-6 s (T2) | T1 note `:147-149`; T2 note `:303` |
| `check-decomp-build-control` alone | 2 s (T1); 3-4 s (T2) | T1 note `:150-152`; T2 note `:304` |
| `check-decomp-control` alone | 6-7 s | T2 note `:305` |
| `check-exact-pure` alone | 119 s (152 s in the decomp suite) | T2 note `:306` |
| `check-play-exact` alone | 1 s (2 s in the fast suite) | T2 note `:307` |
| `check-web-exact` alone | 1-2 s (29 s with a web relink) | T2 note `:308` |
| `check-web-exact-control` alone | 1 s (30 s with a web relink) | T2 note `:309` |
| `check-deferral-empty` | 0-1 s | T2 note `:302` |
| `check-hand`, warm and sampled, per landing | 81 s (decomp-hand), 84 s (exact-hand); 78.1 s before T2 | T2 note `:224-229,300,312-314`; `T2-CHECK-HAND-TIME-1.md:27-29` |
| `check-hand`, cold | 4,681 s, measured once on a loaded machine | T2 note `:288-296`; `T2-CHECK-HAND-TIME-1.md:3-16` |

The cold `check-hand` cost is paid after any change of the exact trace binary or of
the coverage planner: the coverage measurement is repeated, 44 instruction-dump
trace runs for 22 movies in 2 configurations (`T2-CHECK-HAND-TIME-1.md:8-16`;
`mk/ref_pictures.mk:95-96`, `mk/hand.mk:37`). That cost is paid in
`./dev test-warm`, which runs `build`, `decomp`, `core-measure`,
`check-ref-pictures-corpus` (`mk/ref_pictures.mk:66-71`; T2 note `:41-42`).

## Open

- The cold `check-hand` cost is not yet split and has not been re-measured on a
  quiet machine; the 4,681 s figure is one run on a loaded machine
  (`T2-CHECK-HAND-TIME-1.md:3-16`).
