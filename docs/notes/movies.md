# Input movies, what they show, and what they cover

Date: Wed Dec 09 2026.  State: commit `1477ea6`, with the binaries frozen at the
start of this work under `build/movies/bin/` (SHA-256 in section 8).

This note adds six input movies to the two the project already had, so that more
of the game is executed by a test: round 1 played deep, a 9000-frame attract
loop, the options and password screens, the sound test, pause, and seeded
pseudo-random play.  It also records two traps the new movies found, the
coverage of every movie, and the largest functions no movie executes yet.

The short version:

| | before (idle, level1) | after (all eight movies) |
|---|---|---|
| functions executed (ROM + RAM starts) | 780 of 5145 | 997 of 5145 |
| instruction starts executed | 9914 | 13931 |
| new movies that reach their declared last frame | - | 4 of 6 (attract and sound_test trap) |

All six new movies are game-equal-to-rig on every frame the game ran.
`attract` and `sound_test` stopped the game with an unknown indirect target;
the rig runs on (section 6).  The existing `idle` and `level1` are unchanged.

## 1. The movies

All frame numbers below are frames of the movie (frame 0 is the first frame) and
were read from pictures dumped with `--frame-every 60` (or 120/300 where noted)
and viewed as PNGs.  "x" is Ristar's position on the 320-pixel screen.

### idle (existing, 3000 frames, movies/idle.txt)

No input.  Boot logos, the "IN A FAR OFF GALAXY..." story, the title screen,
and the first story cutscene.  Documented in docs/notes/frame_differences.md;
not changed here.

### level1 (existing, 3600 frames, movies/level1.txt)

Start pressed four times, then walk right and jump around the first screen of
planet Flora.  Documented in docs/notes/frame_differences.md; not changed here.

### round1_long (new, 14000 frames)

Script: `movies/round1_long.script.txt`.  Start the game, then hold Right and Up
and press B every 18 frames for the rest of the movie.  Up+Right makes Ristar
grab diagonally, so he climbs walls, grabs enemies and takes star handles; this
is the pattern that carried the movie through the first areas, two deaths and
the continue screen.  Sampled pictures:

| frames | what is on screen |
|---|---|
| 0-1300 | boot logos, story, title, GAME START |
| 1500-1800 | "ROUND 1 PLANET FLORA" card; Ristar appears at x~95 |
| 1900-2400 | walks right past the first plant; the first wall is at x~250 |
| 2460-2700 | climbs the plant and the wall; the camera scrolls up |
| 2900-3300 | upper ledge, stars, a rabbit enemy and a bush |
| 3400-4300 | second wall and vine, more enemies, 200 points |
| 4320-4440 | grabs a star handle, becomes a shooting star; black flight |
| 4500-5100 | lands further into the level, another wall and vine |
| 5100-6300 | 500 points, a rabbit grabbed, another shooting-star flight |
| 6480 | 3 lives; the first death happened by 6660 (2 lives) |
| 6900-8100 | grabs a pole, lands on a high ledge, climbs a vine |
| 8400-8700 | second death; 1 life |
| 9000-11400 | more climbing and grabbing; at 11400 the life counter is 0 |
| 12720 | CONTINUE 5 screen with YES / NO |
| 13080-13200 | GAME OVER!! |
| ~13800-14000 | star field; the game has reset towards the title |

The shooting-star scenes are the black frames at 4380-4500 and 6300-6480; they
are the normal star-handle flight, not a bonus stage.  The continue countdown
was allowed to expire, so the movie shows the game-over path as well.

### attract (new, 9000 frames)

Script: `movies/attract.script.txt`.  No input at all.

| frames | what is on screen |
|---|---|
| 0-600 | SEGA and "2" boot logos, moon |
| 660-780 | "IN A FAR OFF GALAXY..." |
| 1200-2400 | villain and "THE EVIL TYRANT, GREEDY" story scenes |
| 3000 | galaxy |
| 3300-3577 | attract demo: underwater scene, Ristar in a crystal/bubble |
| 3578 | the game stops with `UNKNOWN TARGET 057BDC from 055830 kind c` |
| 3600-4980 | reference only: the demo continues, then the title |
| 6000-6960 | reference only: attract play with "HIGH-SCORE 10000pts" |
| 7980-9000 | reference only: fade and black before the loop restarts |

The rig and the reference emulator run all 9000 frames.  The game traps as the
attract demo starts; see section 6.2.

### options (new, 3400 frames)

Script: `movies/options.script.txt`.

| frames | what is on screen |
|---|---|
| 0-1140 | boot, story, title; Down highlights OPTION, Start enters it |
| 1200-1350 | options screen; Right changes LEVEL NORMAL to HARD, Left back |
| 1500-1700 | CONTROL highlighted; Right swaps to A:GRAB B:JUMP C:GRAB, Left back |
| 1800-1900 | SOUND then PASSWORD highlighted (SOUND is not selected) |
| 1950-2500 | password screen; enters A, H, I, P |
| 2700-2940 | Start confirms "AHIP"; the check screen shows it; rejected, back to options |
| 3000-3180 | Down to EXIT, Start; fade; title screen with GAME START |
| 3200-3400 | Start starts round 1; the movie ends in the black load fade |

The wrong password "AHIP" is rejected without a visible message; the movie
returns to the options screen.  No trap occurs on the password screen.

### sound_test (new, 1740 frames)

Script: `movies/sound_test.script.txt`.  Same opening as `options`, then Down
twice to SOUND and A at frame 1600.  The screen goes black at 1680 (the
transition), and the game stops during frame 1732 with
`UNKNOWN TARGET 061A1C from 0042CE kind c`.  The rig and the reference run the
whole movie and show the sound theater.  See section 6.1.

### pause (new, 3200 frames)

Script: `movies/pause.script.txt`.  Start round 1, then Start at frames 2000,
2300, 2650 and 2950.  The "PAUSE" banner is on screen at 2040-2280 and
2700-2940; the timer and the game are frozen, and unpausing resumes them.

### random (new, 6000 frames)

Script: `movies/random.script.txt`.  Start round 1, then frames 1800-5999 use
the seeded random generator (`seed 20261209`, a new pad state every 15 frames,
never Start).  The movie wanders around the first screen, grabs plants, climbs
and pauses nowhere.  It is a cheap way to reach combinations the hand-written
movies miss.  The generator is documented in section 2.

## 2. Building a movie from a script

`tools/make_movie.py` turns a short script into the committed movie text
format.  A script declares its length in a comment and then gives segments:

```
# frames: 6000
# Start round 1, then run right and jump.
frame 420 press Start
frames 600-1700 hold Right
frames 900-1700 press B every 45
frames 2500-4000 random seed 12345
```

- `frame N press KEYS` sets the buttons on one frame.
- `frames A-B hold KEYS` sets the buttons on every frame of the range.
- `frames A-B press KEYS every N` sets them every N frames in the range.
- `frames A-B random seed N` replaces the whole pad every 15 frames with a
  seeded choice (linear congruential, seed as given); it never presses Start.
- Keys are `Up Down Left Right A B C Start none`, joined with `+`.  The movie
  file uses `UDLRABCS` and `.`.
- A line after `#` is a comment; `# frames: N` is required and is what
  `mk/ref.mk`, `mk/pictures.mk` and `mk/movies.mk` read for the length.

The emitter turns the per-frame pad into the smallest set of `frame buttons`
change lines, starting with frame 0.  Overlapping segments add button bits
together, so "hold Right" and "press B every 45" combine to `RB`.

Commands:

```
./dev movies-generate                      # rebuild every movies/*.txt from its script
python3 tools/make_movie.py movies/x.script.txt
```

Every generated movie is committed next to its script.  The two existing movies
have no script and are never rewritten.

## 3. Measuring coverage

`tools/movie_coverage.py` measures which functions and instruction starts a
movie executes.  The measurement used here is the game's own instruction trace:
`ristar-trace --trace-dump` is streamed through the tool, only the PC field is
kept, and the result is written as a 16 MiB `coverage.bin` (one byte per 24-bit
address).  That file has the same meaning as the reference emulator's
`--coverage` bitmap, so `tools/worklist.py` and `tools/analyze.py` can read it.
Unlike the reference bitmap it also covers the RAM segment at FF9000, so
`fn_FF9000` (71 instructions) is counted when a level load runs it.

- An *instruction start* is counted once per movie, not once per execution.
- A *function* is counted when at least one of its instruction starts ran.
- The cumulative column is the union over the movies above it in the table;
  `idle` and `level1` are the "before" baseline.
- A function that only the reference executes is not counted for a movie that
  traps in the game; this is why `attract` is much smaller here than in the
  reference-only measurement (939 functions / 12,332 starts).

The reference mechanism was also run and reproduces the recorded baseline
exactly: `idle` 4651 instruction starts (336 functions) and `level1` 9226
(731) with a union of 9861, the numbers in logs/0019.  The game trace gives
`idle` 4644 and `level1` 9279 (732, including `fn_FF9000`).  The differences are
the known reference-versus-game divergence (docs/notes/frame_differences.md),
not a measurement change.

Commands:

```
./dev movies-measure                        # trace every movie, cached
./dev movies-report                         # table and top 50, writes report.json
./dev check-movies                          # light game-vs-rig check
python3 tools/movie_coverage.py measure --reference   # old ref coverage.bin mode
```

`measure` takes about 110 s per 3200 frames because the trace is text; a movie
already measured is skipped unless `--force` is given.  `report` and
`summary` are fast.

## 4. Coverage table

The numbers are the output of `./dev movies-report` (the same table is in
`build/movies/coverage/report.json`, which `check-movies` prints).  Movies are
in the order the report unions them: the two baseline movies first, then the
new ones alphabetically.  "new" is over the union of the rows above;
"cumulative functions" is the running union.

| movie | frames | functions | instruction starts | new functions | new starts | cumulative functions |
|---|---|---|---|---|---|---|
| idle | 3000 | 336 | 4644 | 336 | 4644 | 336 |
| level1 | 3600 | 732 | 9279 | 444 | 5270 | 780 |
| attract | 9000 | 351 | 4882 | 14 | 227 | 794 |
| options | 3400 | 446 | 5981 | 24 | 494 | 818 |
| pause | 3200 | 673 | 7986 | 9 | 145 | 827 |
| random | 6000 | 800 | 10607 | 66 | 1308 | 893 |
| round1_long | 14000 | 864 | 11707 | 93 | 1638 | 986 |
| sound_test | 1740 | 399 | 5192 | 11 | 205 | 997 |
| **union** | | **997** | **13931** | | | **997** |

The six new movies take the union from 780 functions / 9914 instruction starts
to 997 / 13931: **+217 functions and +4017 instruction starts** (27.8 % more
functions than the two old movies).  `round1_long` alone contributes 93 new
functions and 1638 new starts; `random` contributes 66 and 1308.

`attract` contributes only 14 functions and 227 starts because the game traps
at frame 3578 of 9000; the reference's full 9000 frames would have contributed
about 939 functions and 12,332 starts, but the game never runs them.

## 5. Largest functions still never executed

Union of all eight movies, top 50 by code bytes.  The one RAM-segment function
`fn_FF9000` is excluded from this list (it is not a ROM function and is covered
when a level load runs the decompressor).  `bytes` counts the function's
instruction bytes, `insns` its instructions.

```
00796C bytes=1558 insns=340 fn_00796C
013582 bytes=666 insns=137 fn_013582
02C928 bytes=634 insns=148 fn_02C928
05068E bytes=606 insns=145 fn_05068E
048DC0 bytes=600 insns=131 fn_048DC0
01C574 bytes=582 insns=118 fn_01C574
01833A bytes=568 insns=137 fn_01833A
01ECCC bytes=536 insns=125 fn_01ECCC
01950E bytes=528 insns=114 fn_01950E
00FBBC bytes=466 insns=111 fn_00FBBC
05BC4A bytes=460 insns=131 fn_05BC4A
0520BA bytes=438 insns=85 fn_0520BA
01B440 bytes=426 insns=102 fn_01B440
027AB2 bytes=424 insns=83 fn_027AB2
0283A0 bytes=420 insns=82 fn_0283A0
027A54 bytes=416 insns=79 fn_027A54
01AF64 bytes=410 insns=101 fn_01AF64
031812 bytes=410 insns=92 fn_031812
023E14 bytes=408 insns=83 fn_023E14
0509D0 bytes=398 insns=99 fn_0509D0
028374 bytes=388 insns=77 fn_028374
02839C bytes=382 insns=78 fn_02839C
019512 bytes=378 insns=76 fn_019512
02A1D4 bytes=376 insns=78 fn_02A1D4
023E0C bytes=376 insns=75 fn_023E0C
03174C bytes=372 insns=86 fn_03174C
01ECF4 bytes=372 insns=78 fn_01ECF4
030AAA bytes=370 insns=74 fn_030AAA
027F28 bytes=370 insns=72 fn_027F28
023E18 bytes=368 insns=76 fn_023E18
01ED28 bytes=366 insns=78 fn_01ED28
02F86A bytes=366 insns=74 fn_02F86A
023462 bytes=362 insns=70 fn_023462
01BEFC bytes=358 insns=98 fn_01BEFC
00F40E bytes=358 insns=83 fn_00F40E
02A0BA bytes=354 insns=73 fn_02A0BA
047588 bytes=348 insns=77 fn_047588
0283A4 bytes=348 insns=66 fn_0283A4
02263E bytes=346 insns=79 fn_02263E
031816 bytes=346 insns=79 fn_031816
02A1D8 bytes=344 insns=71 fn_02A1D8
023988 bytes=344 insns=68 fn_023988
027A58 bytes=344 insns=67 fn_027A58
04F6A4 bytes=338 insns=75 fn_04F6A4
01ED38 bytes=338 insns=72 fn_01ED38
04D970 bytes=336 insns=65 fn_04D970
027AB6 bytes=334 insns=60 fn_027AB6
02F53C bytes=330 insns=68 fn_02F53C
023E10 bytes=330 insns=67 fn_023E10
03180E bytes=328 insns=74 fn_03180E
```

`fn_00796C` (1558 bytes, 340 instructions) is by far the largest unexercised
function.  It and the other sizeable entries are the strongest argument for
another movie: a mode or code path that none of these inputs reach.  The full
attribute list is available with `python3 tools/worklist.py` and in
`report.json`.

## 6. Findings

### 6.1 The sound test traps in the game

`movies/sound_test.txt` selects OPTION, SOUND, A.  The screen fades to black
and the game exits with:

```
UNKNOWN TARGET 061A1C from 0042CE kind c
```

- last frame written by the game: **1731**; the trap is during frame 1732
- game exit status: 3; rig exit status: 0 and 1740 frames
- game and rig are equal on all six columns for all 1732 frames the game ran
  (`fb ram vram cram vsram regs`: compared=1732 equal=1732)
- the reference emulator runs the movie to the end and its `coverage.bin`
  contains 061A1C, so this is real code, not data
- 061A1C is *inside* the analysed function `fn_06176A` (range 06176A-061A72)
  but is not one of its instruction starts; the trap names 0042CE, a
  `jsr (a1)` whose db/indirect.txt entries include `c 0042CE 06176A`, the
  containing entry, but not this second entry at 061A1C
- the bytes at 061A1C decode as `moveq #$3,d7` / `jsr $0000CCAC`

So the sound test is reachable in the rig and in the reference but not in the
translated game: the analysis database lacks 061A1C as a call target.  Nothing
was changed to work around it, by the project's trap rule.

### 6.2 The first attract demo traps in the game

`movies/attract.txt` waits with no input.  At frame 3578, as the underwater
attract demo starts, the game exits with:

```
UNKNOWN TARGET 057BDC from 055830 kind c
```

- last frame written by the game: **3577**; the trap is during frame 3578
- game exit status: 3; rig exit status: 0 and 9000 frames
- game and rig are equal on all six columns for all 3578 frames the game ran
- the reference runs all 9000 frames and its coverage contains 057BDC
- 057BDC is not inside any analysed function range; it decodes as
  `moveq #$0,d1` / `move.b ($41,a0),d0` / `ori.w #$5500,d1`
- the caller, 055830, is `jsr (a1)`; db/indirect.txt lists 13 targets for it
  (057016 through 05AA18) but not 057BDC

This is a second missing indirect target, this time in the attract-demo code.
The existing `idle` movie is 3000 frames and never reaches it; the 9000-frame
`attract` movie is what exposed it.

### 6.3 Game versus rig over the whole movie

Frozen copies under `build/movies/bin/`, `python3 tools/compare_runs.py` with
`--require fb,ram,vram,cram,vsram,regs`.  "full" means every frame of the
declared length; the two trap movies stop early in the game.

| movie | frames | game vs rig |
|---|---|---|
| idle | 3000 | full, equal on all six columns |
| level1 | 3600 | full, equal on all six columns |
| round1_long | 14000 | full, equal on all six columns |
| attract | 9000 | game stops at 3578 (trap); equal on all 3578 |
| options | 3400 | full, equal on all six columns |
| sound_test | 1740 | game stops at 1732 (trap); equal on all 1732 |
| pause | 3200 | full, equal on all six columns |
| random | 6000 | full, equal on all six columns |

The logs are `build/movies/full/<movie>/compare_game_rig.txt`; the exact
game output is in `game.log` and the exit status in `game.exit`.

### 6.4 Against the reference emulator

Report only; partial is expected and is the known timing divergence.  Numbers
are the game versus a fresh `refemu` run of the same movie, six columns;
`fb` is shown as equal/compared, the other columns as equal.

| movie | fb | ram | vram | cram | vsram | regs |
|---|---|---|---|---|---|---|
| attract | 2831/3578 | 479 | 2475 | 3514 | 2934 | 3578 |
| options | 3399/3400 | 217 | 3223 | 3400 | 3399 | 3398 |
| pause | 1757/3200 | 217 | 1575 | 3200 | 3199 | 3190 |
| random | 2115/6000 | 217 | 1575 | 6000 | 5999 | 5998 |
| round1_long | 1812/14000 | 217 | 1575 | 10718 | 7673 | 9458 |
| sound_test | 1731/1732 | 217 | 1552 | 1732 | 1731 | 1732 |

The first differences are the same ones as the old movies: framebuffer 413,
work RAM 172, VRAM 179, VSRAM 796, registers 1388.  Logs are
`build/movies/full/<movie>/compare_game_ref.txt`.

### 6.5 Two-pad input

The movie format has one button string per frame and `run_pad` in
`src/platform/run.c` returns it only for port 0; port 1 always reads 0.  The
game does read pad 2 every frame (`read_pads` at 0044F2 reads A10005), so that
code path executes, but no movie can give it a non-zero pad.  A two-pad movie
is not expressible without changing the movie format or the platform layer.

## 7. How to add a movie

1. Write `movies/<name>.script.txt` with `# frames: N` and segments
   (section 2).  Keep it small: the script, not the 1000-line text file, is what
   a person reads.
2. Run `./dev movies-generate` (or `python3 tools/make_movie.py
   movies/<name>.script.txt`).  Check the generated `movies/<name>.txt` starts
   with `0` and the frame count matches.
3. Run the game alone first with `--frame-every 60 --out /tmp/<name>`, convert
   frames to PNG and look at them.  Change the script until the pictures show
   the situation you want.  Do not guess: a held direction or a delayed press
   changes everything.
4. Run the build tree's game (`build/ristar-headless`) and rig
   (`build/oracle/rig --cycles build/oracle/musashi_cycles.bin --defer
   build/gen/deferred.txt`) over the whole movie, once as is and once with
   `--z80-held` on both, and compare all six columns:
   `python3 tools/compare_runs.py <game> <rig> --require fb,ram,vram,cram,vsram,regs`.
   A trap is a finding; keep the movie and record the exact line.
5. Run `./dev movies-measure` (new movie only: add `--movie <name>` to the
   Python command) and `./dev movies-report`; add the row to this note.
6. Run `./dev check-movies`; its last line must be
   `PASS: check-movies movies=<n> configs=2`.

`check-movies` runs only the first 600 frames of each movie (fewer when the
movie's `# frames:` line says so).  It always uses the build tree's
`build/ristar-headless` and `build/oracle/rig`, never the frozen copies in
`build/movies/bin/` (section 8), which predate the hand-written functions and
the rig's `--defer` option.  The rig runs with `--defer build/gen/deferred.txt`,
the game's deferral set: without it the two part at the first interrupt that
lands inside a hand-written function.  Each movie runs in both sound
configurations of docs/notes/sound_wiring.md, `sound` (Z80 running) and `held`
(`--z80-held`), with the game and the rig always in the same one.  It requires
all six columns and the full frame count, and prints the cached coverage
summary when `build/movies/coverage/report.json` is present.

## 8. Files and frozen binaries

- `movies/{round1_long,attract,options,sound_test,pause,random}.script.txt` -
  the scripts.
- `movies/{round1_long,attract,options,sound_test,pause,random}.txt` - the
  generated movies.
- `tools/make_movie.py` - script compiler.
- `tools/movie_coverage.py` - trace/ref coverage and report.
- `mk/movies.mk` - `check-movies`, `movies-generate`, `movies-measure`,
  `movies-report`.
- `build/movies/bin/` - frozen `ristar-headless`, `ristar-trace`, `rig`,
  `refemu`, `musashi_cycles.bin`.  SHA-256 at the time of the runs:

```
fb33463e4c57bdf6f822768d5f79f49bacabe18c017dda82d98fc44e237b8eec  musashi_cycles.bin
f328539ff944d187bdafa33ba86c8bd74c22732bcac1a915d5dad509a715cadd  refemu
a1a1a63d0ff15f638a40fcd7ad9e86fe31b04846bf89917d00068f156d4e8d91  rig
c965d1ed47d9a39667c513b2b00e2a004080ea2171f10a99628b071acef44ab2  ristar-headless
8d862a02e85b1ed8fb3aa79a927772b8b017eefdd967d0fa0c521ab6e8a527c4  ristar-trace
```

The frozen `ristar-headless` and `rig` reproduce `build/rig/idle/hashes.txt`
for the first 300 frames of `idle`; the frozen `refemu` reproduces
`build/ref/idle` for the first 300 frames.  All full runs in this note used
only these copies.  `build/movies/full/<movie>/` holds the full logs and hash
files; `build/movies/coverage/` holds the game-trace coverage bitmaps and
`build/movies/coverage_ref/` the reference-emulator ones.
