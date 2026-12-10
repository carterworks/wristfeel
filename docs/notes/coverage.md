# Coverage: reaching the rest of the game

This note records how the rest of the game was reached with movies, what the native
game trapped on there, and how each trap was fixed in the analysis database.

**Configuration.** Every game run, comparison and hash in this note was produced
without the Z80 running (no sound linked into the game) — the **z80-held**
configuration. Register the movies and floors below for z80-held. The Z80 sound
driver's own indirect targets are not part of this work.

## Method

1. **Navigation with the rig.** Movies are written as `movies/*.script.txt` and
   compiled with `tools/make_movie.py`. Each candidate was run in `build/oracle/rig`
   (Musashi plus our platform, never traps) with `--frame-every`, and the screens were
   checked on contact sheets before anything was kept. Passwords from outside sources
   were treated as hints and kept only when the screen confirmed them.
2. **Harvest of indirect targets.** For every navigation movie the rig ran with
   `--trace-dump` and a scratch script compared each `jmp`/`jsr` through a register,
   each `rts` to a rewritten return address, and each executed PC against the
   database. Every miss was then resolved **as a whole table**: the code that builds
   the index or loads the base register was read and every reachable slot was added,
   not only the observed one. Rejected candidates are listed below.
3. **Native game.** After `./dev translate` and `./dev build`, every movie was run in
   `build/ristar-headless` to its last frame. A `TRAP` there means a hole in the
   database. Each one was fixed in `db/`, never by changing the code.
4. **Equality.** Every movie was run in the game and in `rig --defer build/gen/deferred.txt`
   for its whole length and compared on fb, ram, vram, cram, vsram and regs
   (`tools/compare_runs.py --require fb,ram,vram,cram,vsram,regs`).
5. **Coverage.** `tools/movie_coverage.py measure --binary build/ristar-trace` per
   movie, then `report`. The same binary and database give the before and after numbers.

## Passwords (verified on screen)

All entered on OPTION > PASSWORD. The letter grid is `ABCDEFG / HIJKLMN / OPQRSTU /
VWXYZ←END`. The cursor starts on A. Letters are entered at 10-frame spacing and Start
confirms. Frame numbers are from the delivered movies.

| password | confirmed (Start) | screen | then |
|---|---|---|---|
| ILOVEU | round_select f1550 | "RD.SELECT ACTIVE" | GAME START (f2070) opens ROUND SELECT |
| DOFEEL | time_attack f1500 | "TIME ATTACK MODE" | GAME START (f2020) opens a selector of 12 bonus areas, ROUND 1-1 .. 6-2 |
| MUSEUM | boss_rush f1510 | "BOSS RUSH MODE" | GAME START (f2030) shows "- BOSS RUSH - FIRST CONTACT IS... RIHO!!", which waits for Start |
| SUPER | long/options_hard_super f1830 | "SUPER MODE ON!!" (f1850) | OPTION shows LEVEL SUPER |

- **Round select.** 21 entries, then it wraps: 1-1, 1-2, 1 BOSS, …, 6-1, 6-2, 6 BOSS,
  ROUND 7-1, ROUND 7 BOSS, LAST BOSS. Right/Left step the sub-round and Down/Up the
  planet. A press less than about 60 frames after the previous one is dropped while
  the list slides, so the movies use 70-frame spacing.
- **CONTROL swap.** With CONTROL swapped (A:GRAB B:JUMP C:GRAB), the password screen
  enters letters with B (the jump button). A (now GRAB) enters nothing: the first take of
  options_hard_super pressed A and entered no letter.
- **LEVEL.** Right toggles NORMAL/HARD. SUPER replaces the shown level.

## Rounds and modes reached

Title cards as shown on screen: ROUND 1 PLANET FLORA, ROUND 2 PLANET UNDERTOW,
ROUND 3 PLANET SCORCH, ROUND 4 PLANET SONATA, ROUND 5 PLANET FREON, ROUND 6 PLANET
AUTOMATON. ROUND 7-1 has no card.

Reached: every -1, -2 and BOSS of rounds 1-6, ROUND 7-1, ROUND 7 BOSS and LAST BOSS
(round select); all 12 bonus areas (time attack); boss rush up to the first boss
(Riho); the SOUND THEATER with every title played; OPTION with LEVEL HARD, CONTROL
swapped and SUPER mode, then play in round 1. Losing every life, the continue
countdown running out and GAME OVER were already covered by `round1_long`; the two
continue answers are `long/continue_yes` and `long/continue_no`:

- **continue_yes** (17000): the round1_long pattern until the lives run out (holds end
  at 12600), the CONTINUE screen counts down from 10 at about 12800, Start at 12900
  takes YES, the ROUND 1 PLANET FLORA card follows at 13200 and round 1 is played
  again, with one more death at about 15100. A Start at 12760 is too early: it lands
  before the screen and the countdown runs out.
- **continue_no** (14400): Right at 12900 moves the cursor to NO, Start at 12960,
  GAME OVER!! from 13160, then the SEGA logo and the story again.

**Not reached:**
- defeating any boss, and so the round-clear path, the planet transitions and the
  ending and credits (every boss and LAST BOSS was entered, none defeated). A seeded
  search on ROUND 1 BOSS (from frame 5800 of `long/r1_boss_random`, 8200 more frames:
  6 held-direction patterns with A, B or C every 12-18 frames and 12 random seeds)
  never moved scene_id (FFE57D) off 2 or game_mode (FFEA00) off 0x0C; random play
  only lost lives. Beating a boss needs a movie written against the fight, which
  needs the boss's state in RAM to be understood first;
- the end of a normal round (no movie reaches a -1 or -2 goal);
- two-pad input: the movie format drives one pad only.

## Database changes

`db/indirect.txt` (346 → 408 edges):

| site | kind | targets | evidence |
|---|---|---|---|
| 055830 | c | 05E970 | object-script walk (below) |
| 0559DC | c | 05BAAA 05BBC8 060708 060744 060E70 060EB0 061516 | object-script walk |
| 02DE64 | j | 02DEA6 02DED0 | rows at 02DE86 are 8 bytes; row = (bit 7 of 2(a0) ? 2 : 0) + byte from 02DE66/02DE76 ∈ {0,1}; rows 0..3 = 02DEA6 02DED0 02DEA6 02DED0 |
| 0127FC | j | 012800 … 01282C (12) | two 6-slot `bra` tables (A0 from 0127D8 / 0127E6), index (E694/E695)&7F ×4; the second ends at 012830, a `bra` target |
| 03467C | j | 17 `bra` slots 034680 … 0346E2 | (A1,A2) pairs set before the `bra` to 034668; offset = byte A2[((1B,a0)+1)&7]; every offset byte read |
| 038894 | j | 038898 … 0388AC (6) | (A1,A2) = (038898,0388B0), (0388A0,0388B8), (0388A8,0388C0); offset bytes {0,4} |
| 00BAA2 | c | 00BB0A 00BC1A 00BC2A 00BCDC 00BB80 | master 00BAD6 has one list 00BADA of (routine,count) records ended by FFFFFFFF |
| 019908 | c | 01FCEC 01FD3C | A4 ∈ {0199BC, 0199E0}; A5 = (18,A4) |
| 01FEA8, 01FEC0 | c | 01FC3C 01FBBA | 01FE98 is called only from 019940/01998C with A5 = (1C,A4)/(20,A4) |
| 02C276 | j | 02C282 | trailing `jmp.l` slot of a `bra` table; state 8 stored at 02C232/02C378 |
| 036FBE | j | 036FCE | trailing slot; #$C stored at 036E2C |
| 03C772 | j | 03C77E | trailing slot; E676=8 stored at 03C75C (observed at 6 BOSS) |
| 03C8EC | j | 03C8F4 | trailing slot; E678=4 stored at 03C8DE |
| 03EA3E | j | 03EA4E | trailing slot; #$C stored at 03EBF2 (observed at 7-1) |
| 004982 | j | 0049B2 | A3 = 0499C (lea at 00491A) or 049B2 (lea at 00492C), +0xA if a bit is set (adda at 00493C): set {0499C, 049A6, 049B2, 049BC}; 0049B2 was missing |

Object-script walk: the interpreter at 0557A4, from the 140 script starts (master
tables 056364 and 056388, 18 blocks each holding count+1 scripts, plus the blocks
0563E8, 0564C8 and 05AEDA). Opcode 0x24 (call) and 0x20 (set-callback, only when flag
bit 7 is set) give targets p+4+sw(p+2). 0x48 branches to p+6+sw(p+4). A negative byte
or 0x70 halts. **Rejected:** 059320, which comes from an 0x20 with a clear flag and is
data.

`db/entries.txt` (22 → 32): destinations of a rewritten return address
(`move.l #imm,(a7)` or `pea imm` followed by `rts`), found by scanning all such
sequences: 023098 (pea at 02306E), 03369C (03368A), 03BE52 (03BE4A), 03C56A (03C51E,
03C53E), 03D714 (03D774, 03D790), 03E93A (0336D6 stores d7, and its only callers
03E8D4/03E922 load d7 = #$3E93A), 03F034 (03F02C), 0489B2 (0489E8), 0531E6 (053A6C),
053AB0 (053A7C, 053AA8).

**Checked complete, no change:** 0042CE; 006C8E (all 46 instruction starts 004C3E-004CA6);
05752A (offsets 0/22/44 only); 01FE4C/6C/86 (A5 is loaded only from 01FCEC/01FD3C).
**Skipped (no evidence):** the trailing slots of 04CAD2 (no store of state 0xC) and
0551D2 (E500 indexes the 10-entry table 054FBC).

## Traps

Fixed (raw lines from the native game):

```
UNKNOWN TARGET 05BAAA from 0559DC kind c      (ILOVEU, leaving OPTION, ~frame 2610)
UNKNOWN TARGET 0049B2 from 004982 kind j      (movies/time_attack.txt, frame 2585)
```

Fixed before the game reached them (rig harvest misses that would have trapped):
0559DC→05BBC8, 0127FC→012800/012818 (3-2), 02DE64→02DEA6/02DED0 (3 BOSS),
03467C slots (4-x, 5-1), 03C772→03C77E (6 BOSS), 03EA3E→03EA4E (7-1), and returns to
03369C 03BE52 03C56A 03D714 03F034 03E93A.

Open: none. After the fixes every delivered movie runs to its last frame in the game
with no trap. The rig harvest of every navigation movie reports no miss, no `rts`
miss and no untranslated PC, other than the FFEA70 RAM trampoline (already handled
by the RAM-code mechanism).

## Movies

Default set (`movies/*.txt`, picked up by the existing wildcards in check-movies,
check-hand and mk/ref.mk):

| movie | frames | content |
|---|---|---|
| round_select | 4400 | ILOVEU → ROUND 3 BOSS (Scorch) fight |
| time_attack | 5000 | DOFEEL → bonus area 1-2 |
| boss_rush | 5000 | MUSEUM → Riho |
| sound_theater | 4400 | every SOUND THEATER title, then back to the title |
| grab_b | 7000 | B (grab) in round 1-1 in every situation (below) |

They add 18,800 frames, about 2 minutes to check-hand, which runs every frame with and
without the hand functions, plus 4 × 600 frames to check-movies.

`movies/long/` is a proposed convention for movies too slow for the default checks.
No wildcard matches it. It holds 61 movies, 429,600 frames: r{1..6}_{1,2,boss},
r7_1, r7_boss, last_boss (grab/jump pattern, 6500 frames) and a `_random` variant of
each (seeded random pad); bonus_{1..6}_{1,2} (7000); boss_rush_jump and
boss_rush_random (10000); options_hard_super (6500); continue_yes (17000) and
continue_no (14400); route_1_1 (6900) and route_1_1_top (7800), see below.

### Equality with the rig and the reference

Game against `rig --defer build/gen/deferred.txt`, full length, fb, ram, vram, cram,
vsram and regs: every frame equal for all 13 default movies and all 61 long movies
(the 8 old default movies included).

Game against the reference emulator (`tools/ref_pictures.py`, the check-ref-pictures
tool, full length), registered in `tests/ref_pictures/floors.txt` at the measured
numbers:

| movie | frames | equal | within 64 px | worst |
|---|---|---|---|---|
| boss_rush | 5000 | 4999 | 5000 | 4 px |
| round_select | 4400 | 3026 | 3027 | 56974 px |
| sound_theater | 4400 | 4399 | 4400 | 4 px |
| grab_b | 7000 | 6999 | 7000 | 6 px |
| time_attack | 5000 | 2510 | 2724 | 26557 px |

round_select and time_attack are equal to the rig on every frame but leave the
reference later in the movie. That is the same class of difference as attract and
idle (docs/notes/frame_differences.md), and it was not diagnosed here.

## Coverage

Not re-measured after the database changes: the measure run and the per-movie
sound-command trace were stopped when the task was re-scoped to the owner's crash
report. The baseline (8 old movies) is 1089 of 5275 functions; build/work/coverage
holds the partial logs.

## The owner's crash report: "it crashed whenever I hit B, and after the first level"

**B in gameplay is not a trap.** The checked movies already press the grab button in
round 1: round1_long has B on 645 frames (Up+Right+B climbs walls, grabs enemies,
poles and star handles), random has 87 frames with B and 87 with C. A new movie,
`grab_b` (7000 frames), presses B in round 1-1 standing (single taps, taps every
8 frames, a 180-frame hold), walking, in the air, with every direction, on enemies
(an enemy grabbed for 100 points at about frame 2520), on walls and poles, walking
left, and inside the pause. It runs to its last frame on the worktree's binary, on
the main checkout's `build/ristar-headless` (sha1 da4c62cf, 18 hand functions), and
through the real SDL keyboard path (`build/ristar-sdl-input`, 569 key events; the
hashes equal the headless run on all 7000 frames). The worktree's game is equal to
`rig --defer` on all six columns for all 7000 frames.

**What B does on the owner's controller.** Steam's controller log
(`~/.local/share/Steam/logs/controller.txt`, 22:35:33) shows a Steam Controller
(Valve receiver 28de:1304, config set `controller_triton`) connecting under app
413080, Steam's desktop configuration. `./play` is not a Steam game, so the
controller types keys. Steam's desktop template (`controller_base/desktop_neptune.vdf`)
binds A to Return, **B to Escape**, Y to Space and X to the on-screen keyboard.
`src/platform/backend_sdl.c` quits on Escape (line 117) with exit status 0 and no
message. Reproduction:

    SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy SDL_INPUT_MOVIE=movies/grab_b.txt \
      SDL_INPUT_QUIT=escape@2520 build/ristar-sdl-input --rom rom/ristar.md --frames 7000 --out /tmp/esc
    # exit 0 after 2521 frames: "script: movie=yes quit=escape quit_frame=2520 key_events=69"

The same mapping makes the controller's A button Return, which is Start (pause), and
leaves no button for jump or grab. This is a platform matter (key bindings and
quit-on-Escape), not missing knowledge in the database. A virtual SDL game controller
could not be tested: a /dev/uinput X-Box 360 pad was taken by Steam Input (its log
shows `configset_45e-28e` at 23:20), not by the game, so the game opened Steam's own
virtual pad. Testing the controller path needs Steam closed or Steam Input disabled
for that device.

**After the first level: not reproduced, because round 1-1 was not finished.** No movie
reaches the end of 1-1, so the level clear, the tally and round 1-2 are still unexercised
and no trap was seen there or anywhere on the way.

- `long/route_1_1` (6900 frames), from a search scored on Ristar's x (FFC020), climbs the
  vine wall at x 2291 (hold Up, B every 12), passes the pillar at x 3011 underneath and
  ends at x 4483 below a ledge with vine poles.
- `long/route_1_1_top` (7800 frames) carries on from route_1_1's frame 6060. Its tail was
  found by a fork search: the headless game objects are linked with
  `--wrap=run_pad,run_frame_done`. At each decision frame the process forks up to 4
  children, each playing one 90- or 300-frame candidate (7 directions x plain/A/B/A-then-B,
  plus seeded macro moves and random pads). Each child is scored on x, on health (FFC038,
  the stars), on lives (FFE578) and on the death flag (FFAEED). The best child's inputs are
  kept. The route drops into the lower passage (Down at 6780), reaches the right edge at
  x 5570, y 943, climbs the vine column at x 5552 and ends on the surface at x 5528, y 335
  with two stars. It equals the rig on all 7800 frames (fb, ram, vram, cram, vsram, regs)
  and runs with no trap. Its picture floor against the reference was not measured.
- East of the surface stands a palm with spikes on its west side: object 03B0 at
  (5592, 520), list 8, in round 1-1's object table. Touching it costs a star, and a run
  that kept trying died there (FFAEED went 1, then 2, HP 0, lives 4 to 3). Searches from
  the surface (frames 7760-15900) and from the column (7320-11280) found no way past it.
  The lower corridor ends at the screen's right edge at x 5570. Object 0154 at (5888, 768),
  flag 1, lies beyond, but whether it is the end of the round is not known.
- A public tool-assisted movie was used as a seed: TASVideos publication 861M, "Genesis
  Ristar by upthorn in 26:44.15" (Gens 9z `.gmv`, 288,811 bytes, 96,249 frames, published
  2007-05-17). It was made on the Japan/Korea ROM, *Ristar - The Shooting Star*. The site's
  republication terms apply. TASVideos lists no full-game movie for a USA/Europe ROM, only
  "bonus areas" runs on the UE Sep 1994 revision, and our ROM's SHA-1 is not among the
  listed versions. It was downloaded to `build/work/coverage/public-movie/` (untracked) and
  read as data by a separate script. Replayed from our control frame (about 1590) at every
  alignment from 1540 to 1640, it desyncs at the first wall (x 380). Its round 1-1 ends at
  its frame 4252: walk right 113 frames, Right+B, Up+A, hold Right+A 180 frames, then 296
  frames with no input (the tally). Splicing that ending onto our route at every 10th frame
  from 6900 to 7440, and trying grab patterns at the column and the palm, never set the
  round's end. None of its inputs are in any committed movie.

## Findings outside this task

- `./dev check-movies` fails as written:
  `FAIL: compare game-rig-attract ram` / `FAIL: check-movies attract game differs from rig`
  (ram first_diff=236). The rig runs without `--defer` while the game uses the deferral
  set in build/gen/deferred.txt. The same happens on `level1` with or without these
  database changes. With `--defer build/gen/deferred.txt` every movie is equal on all
  six columns. Owner: mk/movies.mk.
- On a fresh build/, `./dev build` fails because src/game/hand/*/fn_*.c include
  `names.h`, which only check-names makes. Workaround:
  `./dev -- python3 tools/names.py export-header --db db/names --out build/gen/names.h`.
- `movies-measure` defaults to build/movies/bin/ristar-trace, which a fresh checkout
  lacks. Pass `--binary build/ristar-trace`.
