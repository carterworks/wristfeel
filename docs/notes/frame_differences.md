# Frame differences against the reference recording

**Answer (Wed Dec 09 2026, after the fixes below): the game is visibly correct.**  On the six
gameplay and menu movies (`level1`, `options`, `pause`, `random`, `sound_test`, `round1_long`,
31 940 frames) every frame but one per movie (five in `round1_long`) is pixel-identical to the
reference emulator, and the exceptions differ by 4-14 pixels on a single frame each.  Those
exceptions, and the long stretches of `idle` (376 frames) and `attract` (5485 frames), are
timing, not wrong pictures: the same scene shown a few frames earlier than the reference,
because the reference has a few more lag frames (frames where the game's per-frame work misses
the vertical interrupt) in one CPU-heavy cutscene.  The evidence is state, not only pixels:
the reference's own VDP state rendered by our renderer reproduces the reference picture on
every steady frame, the work RAM outside the stack equals the reference at every frame end before
`idle`/`attract` 2573 apart from half-written buffers in loading frames that converge again, and from there on our state equals the reference's state 1-12 frames
later.  A player would see nothing: a sprite one frame late in a lag frame, a cutscene that
starts and fades 1-5 frames (17-83 ms) earlier, and in the attract demo, which then runs 12
frames ahead, decorative birds in other places.  Two causes of wrong pictures were found and
fixed: the YM2612 busy bit (a hardware value the game polls) and the sprite dot limit (a
renderer defect).  Cycle-exact timing stays parked.

This answer was measured before sound was wired and holds today for the z80-held test
configuration only.  **With sound on (the game as played) it does not hold: see
section 0.**

## 0. With sound on: a different playthrough from about frame 414 (KNOWN, OPEN DEFECT)

**This is a defect, not an accepted result.**  Since sound was wired into the game
(`docs/notes/sound_wiring.md`), the game as played (the "sound" configuration: the Z80
runs the translated sound driver) and the reference emulator run the same input movie
into two different, self-consistent playthroughs.  The tables in section 1 and the floors
in `tests/ref_pictures/floors.txt` describe the game with the Z80 held (the "z80-held"
test configuration, `--z80-held`, available only in the headless and trace
binaries), which is the pre-sound game exactly.  `./dev check-ref-pictures` measures both;
the sound configuration has its own, much lower floors in
`tests/ref_pictures/floors_sound.txt`.

| movie | frames | equal, z80-held (floor) | equal, sound (floor) | within 64 px, sound (floor) |
|---|---|---|---|---|
| attract | 9,000 | 3,515 (3,515) | 5,282 (5,282) | 5,620 (5,620) |
| idle | 3,000 | 2,624 (2,624) | 2,683 (2,683) | 2,792 (2,792) |
| level1 | 3,600 | 3,599 (3,599) | 2,086 (2,086) | 2,313 (2,313) |
| options | 3,400 | 3,399 (3,399) | 3,399 (3,399) | 3,400 (3,400) |
| pause | 3,200 | 3,199 (3,199) | 1,757 (1,757) | 1,854 (1,854) |
| random | 6,000 | 5,999 (5,999) | 2,115 (2,115) | 2,669 (2,669) |
| round1_long | 14,000 | 13,995 (13,995) | 1,812 (1,812) | 1,987 (1,987) |
| sound_test | 1,740 | 1,739 (1,739) | 1,739 (1,739) | 1,740 (1,740) |

Measured by `./dev check-ref-pictures` at batch 0021i (both configurations in one run); the
floors are the measured values.  The z80-held column equals the strict floors exactly.

Mechanism, measured on level1:

1. The game's 68000 polls a busy byte at Z80 RAM `0x1FFF` (through the bus grant at
   `0xA00000 + 0x1FFF`) before it hands the driver a command.  Before sound was wired,
   nothing wrote that byte, so every poll read 0.  Now the translated driver sets it
   (0x2A) while it works.
2. Our 68000 is 28-133 master clocks ahead of the reference at these polls (the known
   68000 timing lead, `trace-compare`).  The Z80 side is exact: fed the reference's
   access times, the sound subsystem reproduces every Z80 write with time difference 0
   (`./dev check-sound`).
3. The first poll that reads a different value is at frame 414: ours reads `00` at master
   clock 371,061,956, the reference reads `2a` at 371,062,005 (49 mclk later).
4. A poll that sees "busy" where the reference saw "free" (or the reverse) moves when a
   sound command is sent, which moves the random-number use: a lag frame at 1,388
   (frame counter `FFAE10`, RNG `FFEA22`/`FFEA26`), visible on screen from frame 1,748.
   From there the run is a different playthrough of the same inputs.
5. With the Z80 held, the game equals the pre-sound game on every frame and hash
   column of all eight movies (sound_wiring.md, "Two configurations"), so the whole
   difference comes from the running Z80; the earliest effect measured is this poll.
6. The game equals the rig (the same `io.c` and `sound.c` around a reference 68000
   core) on the first 600 frames of every movie in both configurations
   (`./dev check-movies`): the sound path is deterministic and the same on both sides;
   what differs from the reference emulator is the 68000's timing.

A lead for the diagnosis task: on five movies the sound configuration's equal counts are
the counts this note measured before the YM2612 busy-bit fix (level1 2085, pause 1756,
random 2114, sound_test 1738, round1_long 1811; section 1, "equal before"), exactly at
batch 0021h and plus one frame each at 0021i.  Both
are the same visible divergence (the playthrough splits in the first level and only the
menus and transitions still match), not evidence that the busy bit is lost.  Not
measured: whether both lose the same lag frame (1,388 on level1).

The fix belongs to the 68000's timing at these polls (closing the 28-133 mclk lead), not
to the sound model, and has its own task.  Until it lands, the strict floors are held in
the z80-held configuration and the sound configuration's floors only guard against
further loss.

## 1. Equal frames per movie

Frames whose framebuffer equals the reference's (`./dev check-ref-pictures`, tolerance 64
pixels of 71 680 visible).  "Before" is HEAD `e76d107` platform sources, "after" is the
working tree described in `docs/notes/platform_fixes.md` (busy bit + dot limit).

| movie | frames | equal before | equal after | within 64 px after | worst frame after |
|---|---|---|---|---|---|
| level1 | 3600 | 2085 | 3599 | 3600 | 6 px |
| options | 3400 | 3383 | 3399 | 3400 | 6 px |
| pause | 3200 | 1756 | 3199 | 3200 | 6 px |
| random | 6000 | 2114 | 5999 | 6000 | 6 px |
| sound_test | 1740 | 1738 | 1739 | 1740 | 6 px |
| round1_long | 14000 | 1811 | 13995 | 14000 | 14 px |
| idle | 3000 | 2593 | 2624 | 2694 | 70 746 px |
| attract | 9000 | 3501 | 3515 | 3591 | 71 680 px |

Game against rig after the fixes: all six columns (fb, ram, vram, cram, vsram, regs) equal on
every frame of all eight movies, with a game binary linked from the shared translated objects
and the final platform sources, and a rig built from the same sources.

## 2. Classification with causes

Classes: (A) same VDP state, different picture = renderer; (B) different VDP state because
the game state diverged through a hardware value the game read; (C) the same pictures shifted
in time, or a sub-frame timing difference.

| movie | frames | class | pixels | cause | evidence |
|---|---|---|---|---|---|
| level1, options, pause, random, round1_long (before) | level1 1752-3336 and similar runs, ~1500 frames per movie | B, **fixed** | 1-536 | YM2612 status bit 7 at `0xA04000`: the 68000-side YM write routine `0x0C998C` polls `btst #7,(0xA04000)` at `0x0C9992`; our port returned 0, the reference busy for ~1344 mclk after each data write.  The sound update was shorter, the main loop met the interrupt elsewhere, the object state drifted from frame 168 (the "flying creature" pixels) | `docs/hw/timing_spec_2.md` sections 3.7 and 4.2; level1 2085 -> 3599 equal frames with only this change |
| round1_long | 3667, 3679, 3703, 3878, 3919, 5975-5980, 6041, 6043, 6187 (14) | A, **fixed** | 1-13 | sprite dot limit: the sprite crossing the 320-pixel line limit was dropped, the reference draws it up to the limit | RAM, VRAM, CRAM, VSRAM and registers equal at those frame ends; our renderer on the reference's state gave our pixels; `docs/hw/platform_spec.md` section 10 |
| all eight movies | 413 | C | 6 | lag frame: the vertical interrupt lands inside `object_script_run` (`0x4FCA`, its step `0x5050`) while it rebuilds the sprite buffer at `FFEC00`; `vint_upload_sprites_and_palette` (`0x4314`) DMAs the half-built buffer.  Frame 412 ends at PC `0x5058` in the reference and `0x508A` in ours; the work RAM outside the stack is equal; SAT entry 37 (`0xA928`) differs on 413 only | per-frame states of both runs |
| round1_long | 5606, 13457, 13880, 13882 | C | 4-14 | the same half-built sprite buffer: frame-end PCs `0x50AE/0x508C`, `0x5018/0x50C4`, `0x5080/0x50BE`, `0x506E/0x50AA` (reference/ours) the frame before; `FFEC00` differs at that frame end and the SAT the next frame, then both are equal again | per-frame states |
| idle, attract | 2576-2999 (idle 376 frames); attract 2576-8999 | C | up to 70 746 | the cutscene that starts at 2573 is CPU-bound: both runs miss the vertical interrupt every ~3 frames, the reference 31 times in 2500-2759, ours 27.  Our scene logic is 1-5 frames ahead while the interrupt-driven parts (palette fade, two-frame flicker) run on the frame clock, so many frames combine the two at phases the reference never shows (no exact match at any offset) | work RAM outside the stack (`FF0000-FFFBFF`) equal at every frame end up to 2572 except transient half-written buffers in loading frames (202-220, 590-615, 1446-1540) that converge; the plane-A row request `FFF100` is issued at 2573 by us, 2574 by the reference; frame-end PCs per frame; frames 2831-2918 equal the reference 5 frames later; `idle/diff_002739.png` is the same star field scrolled further |
| attract | 4000-8999 | C | 0-480 at the best offset | consequence of the lead: the attract demo plays the same input 11-12 frames ahead of the reference (Ristar, scroll, HUD identical at +12); the decorative birds in the background sit elsewhere because their pattern follows the frame clock, not the demo | ours 6400 against reference 6412: 480 px, all on the small birds; object slots `FFC800-FFD0FF` hold the same objects in other order |

What causes the extra lag frames in the reference was narrowed but not chased (class C is
parked): it is CPU throughput in this one cutscene, not a value read from hardware.  The
phase-dependent interrupt entry cost (`docs/hw/timing_spec_2.md` section 1) does not change
it (27 lag frames with and without it).  The candidates left are the other rules of that
specification that change the 68000's speed: the opcode costs of section 2.8 (the translator
and the cycle table, not `src/platform`), the data-dependent DIVU/DIVS/MULU/MULS costs of
sections 2.1-2.7, and interrupt acceptance before the refresh charge (section 1.5).

## 3. Evidence to look at

Binaries frozen in `build/pictures/bin/` (SHA256SUMS there): `ristar-headless` is the shared
translated objects linked with the final platform sources (`0ed22b7a...`), `rig` the rig
from the same sources, `refemu` the reference.  Regenerate with
`./dev pictures MOVIE=<movie>`.

```
build/pictures/level1_side_by_side.mp4   build/pictures/level1_contact.png   build/pictures/level1/diff_000413.png
build/pictures/idle_side_by_side.mp4     build/pictures/idle_contact.png     build/pictures/idle/diff_00*.png
build/pictures/round1_long_side_by_side.mp4  build/pictures/round1_long_contact.png  build/pictures/round1_long/diff_*.png
build/pictures/<movie>/compare_game_ref.txt, compare_game_rig.txt, pixel_stats.txt, picture_matches.txt
build/pictures/before-1477ea6/           the earlier pictures (section 4)
```

The check `./dev check-ref-pictures` reruns the game and the reference on all eight movies and
fails when a movie's equal or within-64-pixel count falls below `tests/ref_pictures/floors.txt`.

## 4. The earlier analysis at commit 1477ea6 (superseded)

Kept for the record; its numbers are the "before" column of section 1, its level1 "flying
creature" difference was the YM2612 busy bit, and its pictures now live under
`build/pictures/before-1477ea6/`.


Date: Wed Dec 09 2026.  State: commit `1477ea6` (see section 1).

Question: on the frames where the game's framebuffer hash differs from the reference
emulator's recording, are the pictures the same pictures arriving a frame early or late
(a timing offset), or are they wrong pictures (missing sprites, wrong palette, wrong
scroll, garbage)?

Answer in one paragraph: **mixed**.  `level1` is *not* a whole-frame offset: 1514 of the
1515 differing frames are not pixel-identical to any reference frame anywhere in the movie
(not just within +-3), and the pixel-wise best match for every sampled frame is the same
frame (k=0) with only 1-536 differing pixels of 71,680 (median 166, 0.23 %).  CRAM is equal
on all 3600 frames and VSRAM on 3599, so neither palette nor scroll.  The scene is the same
at the same time; the difference is local content - most visibly a small flying creature
that one side draws and the other does not, plus a few sprite-edge and HUD pixels.  `idle`
is identical on 2593 of 3000 frames, and its story sequence 2576-2918 *is* a real timing
offset in the opposite direction from a lag: our animation runs **ahead** of the reference.
Our frames 2576-2588 are pixel-identical to reference 2577-2590 (1-3 frames later), and 88
consecutive frames 2831-2918 are pixel-identical to the reference 5 frames later (frame 2850
is byte-for-byte reference 2855).  The palette fade is ahead by the same 2-5 frames.  In
between (2589-2830) and at the end (2941-2999) the same scene is 39-851 pixels off but never
pixel-identical, so those frames are "same picture, slightly different pixels" rather than a
clean offset.  Nothing is garbage: every differing picture shows the same screen as the
reference, with no missing background, font or tile set and no wrong scroll of the level.

### 1. State of the binaries

`build/ristar-headless`, `build/oracle/rig` and `build/oracle/refemu` were copied to
`build/pictures/before-1477ea6/bin/` at the start of this work (other workers were editing `src/platform`
and rebuilding `build/`).  All runs below used only those copies.  SHA-256:

```
fb33463e4c57bdf6f822768d5f79f49bacabe18c017dda82d98fc44e237b8eec  musashi_cycles.bin
f328539ff944d187bdafa33ba86c8bd74c22732bcac1a915d5dad509a715cadd  refemu
c85139af44bec2ff7e8e11a5349834bb2fc0dd90af6a3ae89a6b19946fa894c1  rig
d675ef83bb4f2a7470e76f43b10935e8beb8aa6a3264649e3fc975fdaea59c8f  ristar-headless
```

`build/pictures/before-1477ea6/bin/SHA256SUMS` holds the same list.  `git log` head was `1477ea6 Log
integration checks 0020`; `git status` showed only `tools/m68k/emit.py`,
`tools/m68k/program.py`, `tools/translate.py` and `tools/worklist.py` modified (no
`src/platform` change) at the time the binaries were copied.  The tree kept changing while
this work ran (other workers added files and edits under `src/platform`, `mk/`, `tools/` and
`oracle/`), so a later `git status` lists many more entries; every run here used only the
frozen copies, and their six-line compare against `build/ref` still equals log 0020's
numbers, which is what fixes the state.

The copies reproduce log 0020's numbers exactly, so by the task's rule the state is
**commit 1477ea6**:

```
game vs build/ref/idle     (build/pictures/before-1477ea6/idle/compare_game_ref.txt)
fb: compared=3000 equal=2593 first_diff=413
ram: compared=3000 equal=488 first_diff=168
vram: compared=3000 equal=2496 first_diff=181
cram: compared=3000 equal=2958 first_diff=2578
vsram: compared=3000 equal=2585 first_diff=2577
regs: compared=3000 equal=2999 first_diff=168

game vs build/ref/level1   (build/pictures/before-1477ea6/level1/compare_game_ref.txt)
fb: compared=3600 equal=2085 first_diff=413
ram: compared=3600 equal=209 first_diff=168
vram: compared=3600 equal=1580 first_diff=181
cram: compared=3600 equal=3600 first_diff=-
vsram: compared=3600 equal=3599 first_diff=796
regs: compared=3600 equal=3597 first_diff=168
```

Both are log 0020 K6's numbers line for line.

The game's own pixels were compared, not the rig's: the game binary already writes PPM
frames through the shared `src/platform/snapshot.h` writer (`--frame-every 1`), so no
source change was needed anywhere, and `oracle/` is untouched.  As the required proof that
these are the game's pictures, the game and the rig agree on all six columns on every frame
of both movies, from the same copies:

```
game vs rig, idle      fb/ram/vram/cram/vsram/regs: compared=3000 equal=3000
game vs rig, level1    fb/ram/vram/cram/vsram/regs: compared=3600 equal=3600
```

A fresh `refemu` run made from the same copy is byte-identical to the recorded runs
(`compare_runs.py` on all six columns: 3000/3000 and 3600/3600 equal), so the recording and
the fresh reference pictures are the same run.

Runs: `build/pictures/before-1477ea6/runs/<movie>/{game,ref,rig}/hashes.txt` and, for `game` and `ref`,
`frames/NNNNNN.ppm` for every frame (320x224).  The framebuffer hash covers the 320x240
framebuffer buffer; the PPM covers the 320x224 visible area.  Every hash-differing frame of
both movies also differs inside the visible area (checked over all 1922 differing frames),
so no difference is hiding in the 16 bottom rows.

### 2. Hash offsets, +-3 (part 1)

Rule: a frame equal at k=0 is counted only there.  An offset match is counted only for
frames that differ at k=0, so a still picture cannot inflate a lag.  `ours[N]` is compared
with `ref[N+k]`; `k=+1` means our frame equals the reference's *next* frame.

| movie | column | equal k=0 | differ | equal at some k | k=-3 | k=-2 | k=-1 | k=+1 | k=+2 | k=+3 | no k |
|---|---|---|---|---|---|---|---|---|---|---|---|
| level1 | fb    | 2085 | 1515 | 1    | 0 | 0 | 0 | 1 | 0 | 0 | 1514 |
| level1 | cram  | 3600 | 0    | 0    | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| level1 | vsram | 3599 | 1    | 0    | 0 | 0 | 0 | 0 | 0 | 0 | 1 |
| level1 | vram  | 1580 | 2020 | 2    | 0 | 0 | 0 | 2 | 0 | 0 | 2018 |
| idle   | fb    | 2593 | 407  | 52   | 34 | 1 | 29 | 34 | 10 | 34 | 355 |
| idle   | cram  | 2958 | 42   | 42   | 15 | 13 | 6 | 16 | 31 | 39 | 0 |
| idle   | vsram | 2585 | 415  | 38   | 7 | 6 | 1 | 2 | 17 | 31 | 377 |
| idle   | vram  | 2496 | 504  | 13   | 0 | 0 | 0 | 3 | 8 | 2 | 491 |

Extra columns (not asked for, useful for the diagnosis):

| movie | column | equal k=0 | differ | equal at some k | no k |
|---|---|---|---|---|---|
| level1 | ram | 209 | 3391 | 0 | 3391 |
| level1 | regs | 3597 | 3 | 1 | 2 |
| idle | ram | 488 | 2512 | 0 | 2512 |
| idle | regs | 2999 | 1 | 0 | 1 |

Frames that match at only one offset (a clean offset signature): `level1` fb only k=+1: 1
frame; `level1` vram only k=+1: 2 frames; `idle` fb only k=-3: 6, k=+1: 3, k=+2: 7, k=+3: 4;
`idle` cram only k=+3: 8; `idle` vsram only k=+2: 1, k=+3: 17.

### Runs of consecutive framebuffer differences

`level1` (3600 frames), 9 runs:

| start | length | frames with an offset match inside the run | frames with no k match |
|---|---|---|---|
| 413 | 1 | - | 1 |
| 419 | 1 | +1: 1 | 0 |
| 1750 | 1 | - | 1 |
| 1752 | 77 | - | 77 |
| 1835 | 240 | - | 240 |
| 2126 | 1161 | - | 1161 |
| 3300 | 32 | - | 32 |
| 3334 | 1 | - | 1 |
| 3336 | 1 | - | 1 |

`idle` (3000 frames), 6 runs:

| start | length | frames with an offset match inside the run | frames with no k match |
|---|---|---|---|
| 413 | 1 | - | 1 |
| 419 | 1 | +1: 1 | 0 |
| 2576 | 343 | -3: 32, -1: 27, +1: 31, +2: 8, +3: 32 | 295 |
| 2920 | 1 | -3: 1, -1: 1, +1: 1 | 0 |
| 2922 | 2 | -3: 1, -2: 1, -1: 1, +1: 1, +2: 2, +3: 2 | 0 |
| 2941 | 59 | - | 59 |

The other columns' runs: `level1` vsram differs at 796 only (one frame, whose framebuffer is
equal); `level1` regs at 168, 1388, 1464 (single frames, none of them framebuffer-differing);
`level1` cram never.  `idle` cram differs at 2578 and 2580-2620 (42 frames, the fade);
`idle` vsram differs on 415 frames, all in the story scene: runs (2577,4), (2582,1),
(2585,1), (2587,1), (2589,1), (2591,2), (2594,2) and one long run 2597-2999 (403 frames);
`idle` regs at 168 only.

So the offset is *not* a constant lag that starts once and stays: `level1`'s runs are
scattered and carry no offset at all, while `idle` has one long run with a drifting 1-5
frame lead (section 4).

### 3. Pictures (part 2)

Three panels per file: ours on top, reference in the middle, difference mask
(differing pixels white on black) at the bottom, each at 2x, frame number in the top-left
corner.  640x1372 PNG.  `differing_pixels` counts pixels of the 320x224 visible area
(71,680 total); `bbox` is `x0,y0..x1,y1` in frame coordinates.  "columns" lists the hash
columns that differ on that frame.

`level1` (first difference 413, eight frames over the whole movie; every one is in the
"no match within +-3" class except 419):

| frame | px | bbox | columns that differ | what is different |
|---|---|---|---|---|
| 413 | 8 | 90,131..198,179 | fb,ram,vram | boot logo ("2" over a star field): 8 scattered star/text pixels; CRAM, VSRAM and registers equal, so not palette or scroll |
| 1750 | 1 | 0,48..0,48 | fb,ram,vram | one pixel at the left edge of the "ROUND 1" screen |
| 2015 | 129 | 150,46..307,134 | fb,ram,vram | two small flying creatures and a few sprite-edge pixels; the level and HUD are identical |
| 2416 | 60 | 51,37..319,59 | fb,ram,vram | a small blue creature at the left and a few pixels at the right edge; the rest of the level is identical |
| 2564 | 276 | 10,40..177,78 | fb,ram,vram | a flying creature, the plant edge and a few HUD timer pixels |
| 2706 | 124 | 122,50..243,112 | fb,ram,vram | sprite pixels around Ristar and one creature |
| 2996 | 219 | 197,38..319,105 | fb,ram,vram | the flying creature at the right plus sprite edges |
| 3336 | 1 | 209,61..209,61 | fb,ram,vram | one pixel inside the level |

`idle` (first difference 413, eight frames; all are in the no-match class except 419):

| frame | px | bbox | columns that differ | what is different |
|---|---|---|---|---|
| 413 | 8 | 90,131..198,179 | fb,ram,vram | same boot-logo pixels as level1 413 |
| 419 | 4 | 54,137..77,138 | fb,ram,vram | boot logo; our picture is byte-identical to reference 420 while ours 420 repeats it, so the reference shows one extra pose at 419 that ours skips |
| 2661 | 12298 | 0,0..319,223 | fb,ram,vram,vsram | the cutscene's star field (bright star and comet): ours is 5 frames ahead (best match reference 2666, 515 pixels left) |
| 2747 | 3745 | 0,0..317,223 | fb,ram,vram,vsram | same star field, 5 frames ahead (best match reference 2752, 591 pixels left) |
| 2765 | 13056 | 0,0..317,223 | fb,ram,vram,vsram | same star field, 5 frames ahead (best match reference 2770, 562 pixels left) |
| 2833 | 24 | 156,1..162,13 | fb,ram,vram,vsram | one twinkle sprite; pixel-identical to reference 2838 (5 frames ahead) |
| 2920 | 13 | 156,84..162,90 | fb,ram,vram,vsram | one twinkle sprite in the galaxy scene; pixel-identical to reference 2919 and 2925 (a 2-frame flicker, so +-1 aliases) |
| 2970 | 851 | 51,0..267,195 | fb,ram,vram,vsram | galaxy scene: every star's sparkle shape differs, i.e. the twinkle animation is at a different point |

Pixel statistics over all hash-differing frames (full tables in `pixel_stats.txt`):

| movie | frames | min | p25 | median | p75 | max | >1000 px |
|---|---|---|---|---|---|---|---|
| level1 | 1515 | 1 | 95 | 166 | 248 | 536 | 0 |
| idle | 407 | 4 | 183 | 2661 | 14960 | 70800 | 148 |

`level1` per run: 413: 8 px; 419: 4; 1750: 1; 1752-1828: median 148, max 283; 1835-2074:
median 130, max 420; 2126-3286: median 175, max 536; 3300-3331: median 72, max 116; 3334
and 3336: 1.  `idle` per run: 413: 8; 419: 4; 2576-2918: median 3207, max 70800 (148
frames over 10,000 pixels); 2920: 13; 2922-2923: 324; 2941-2999: median 722, max 932.

### 4. Are the differing pictures reference pictures from another time?

For every differing frame the picture was compared against **all** 3000 or 3600 reference
pictures, not just +-3 (`picture_matches.txt`).  This is the decisive test for "the same
picture arriving early or late":

| movie | differing frames | pixel-identical to a reference frame somewhere | identical to no reference frame anywhere |
|---|---|---|---|
| level1 | 1515 | 1 | 1514 |
| idle | 407 | 105 | 302 |

Where the identical pictures are:

`level1`

| frames | count | offset to a pixel-identical reference frame |
|---|---|---|
| 419 | 1 | +1 (reference 420) |

`idle`

| frames | count | offset to a pixel-identical reference frame |
|---|---|---|
| 419 | 1 | +1 (reference 420) |
| 2576-2577 | 2 | +1 |
| 2578 | 1 | +1, +2 |
| 2579-2580 | 2 | +2 |
| 2581-2583 | 3 | +3 |
| 2584-2588 | 5 | +2 |
| 2589-2830 | 242 | none anywhere |
| 2831-2918 | 88 | +5 (many extra offsets appear where the scene is static or a 2-frame flicker: 2858-2916 also match +7, +9, ... and some -1..-49) |
| 2919-2940 (differing: 2920, 2922, 2923) | 3 | +5 and +-1 aliases of the 2-frame flicker |
| 2941-2999 | 59 | none anywhere |

A positive offset means our frame shows the picture the reference reaches later: **our
animation is ahead**, not behind.  So the drift is: 1-3 frames ahead as the cutscene starts
(2576-2588), 5 frames ahead through the galaxy stretch (2831-2918), and in between a 3-7
frame lead that never lands exactly (next subsection).

### Near matches, where no exact picture exists

Best whole-frame match and the pixels left after that shift (ours[N] against ref[N+k]):

| frame | best match | differing pixels after the shift |
|---|---|---|
| 2575 | k=0 | 0 |
| 2600 | k=+3 | 196 |
| 2625 | k=+4 | 532 |
| 2650 | k=+7 | 567 |
| 2675 | k=+5 | 567 |
| 2700 | k=+5 | 647 |
| 2725 | k=+5 | 436 |
| 2750 | k=+5 | 702 |
| 2775 | k=+5 | 561 |
| 2800 | k=+5 | 293 |
| 2825 | k=+5 | 39 |
| 2850 | k=+5 | 0 |
| 2875 | k=+5 | 0 |
| 2900 | k=-1 | 0 |
| 2925 | k=-1 | 0 |
| 2950 | k=-2 | 528 |
| 2975 | k=+12 | 692 |

The cutscene picture alternates between two brightness states on consecutive frames: the
mean framebuffer value sits at about 97 or about 152 depending on the frame, and the two
runs are out of phase (e.g. at 2580 ours is 97 while the reference is 152, and at 2582 ours
is 152 while the reference is 97).  That is why exact matches exist at several neighbouring
offsets and why 2589-2830 has none: the two runs are on different phases *and* at slightly
different points of the fade at once.  A vertical whole-frame shift of up to 4 lines does
not reduce the difference at the best time offset (2661: 515 pixels at dy=0; 2747: 591;
2765: 562), and at 2970 no shift in -2..2 helps (851 pixels at (0,0)), so these are not the
same picture moved a pixel either.

The palette fade behind this is ahead too: CRAM differs on 42 frames (2578, 2580-2620);
each of them equals some reference CRAM within +-3, and on every frame from 2597 to 2620 the
CRAM of ours[N] equals reference N+3 exactly, i.e. the fade is 3 frames ahead there.  At
frame 2600 ours is one step of the 3-bit CRAM ladder lower in every channel (our 0x22 where
the reference has 0x44, e.g. 0x002222 against 0x004444), which is reference 2603's palette:
the same picture 3 frames further into the fade.

### 5. Why `level1` frames differ

`level1` 1750 onwards: every differing frame is the same level view as the reference.  The
differences are local: 1-536 pixels, always in CRAM-equal frames and, for all 1515 of them,
VSRAM-equal too (the one VSRAM difference of `level1` is frame 796, whose framebuffer is
equal), always with VRAM differing.  The largest ones are small flying creatures on the
left/right of the screen that one side draws and the other does not, and a few pixels on the
edges of plants, Ristar and the HUD.  A spatial shift does not explain them either: for
frames 1800, 2500, 2564 and 2996 the best of the 25 shifts (dx,dy in -2..2) is (0,0) with the
same pixel count, so the sprite pixels are genuinely different, not a sprite drawn one pixel
to the side, and the previous/next reference frame does not explain them either (the in-box
difference against reference N-1 and N+1 is not lower).  Because work RAM already differs
from frame 168 (interrupt entry cost, FIFO stall exit and per-instruction cycle counts,
docs/notes/platform_fixes.md), the object state differs slightly; VRAM differing on these
frames says the uploaded sprite tiles are part of the difference.

### 6. Files (part 3) and how to regenerate

```
build/pictures/before-1477ea6/bin/                                  the four frozen binaries + SHA256SUMS
build/pictures/before-1477ea6/runs/<movie>/{game,ref,rig}/          hashes.txt, frames/*.ppm
build/pictures/before-1477ea6/<movie>/offsets.txt                   part-1 tables (per column, plus runs)
build/pictures/before-1477ea6/<movie>/pixel_stats.txt               pixel counts for every differing frame
build/pictures/before-1477ea6/<movie>/picture_matches.txt           identical reference frames anywhere
build/pictures/before-1477ea6/<movie>/diff_frames.txt               the chosen frames and their statistics
build/pictures/before-1477ea6/<movie>/diff_NNNNNN.png               three-panel pictures (640x1372)
build/pictures/before-1477ea6/<movie>/compare_game_ref.txt          game vs reference (six lines)
build/pictures/before-1477ea6/<movie>/compare_game_rig.txt          game vs rig (six lines)
build/pictures/before-1477ea6/level1_contact.png                    30 pairs, frame 0,120,...,3480 (640x27832)
build/pictures/before-1477ea6/level1_contact.txt                    row, frame, y of ours, y of reference
build/pictures/before-1477ea6/level1_side_by_side.mp4               all 3600 frames, ours left, ref right, 60 fps
build/pictures/before-1477ea6/idle_contact.png                      25 pairs, frame 0,120,...,2880 (640x23192)
build/pictures/before-1477ea6/idle_contact.txt
build/pictures/before-1477ea6/idle_side_by_side.mp4                 all 3000 frames, 60 fps
```

Sizes: `level1_contact.png` 1,017,200 B; `level1_contact.txt` 582 B;
`level1_side_by_side.mp4` 7,143,183 B (644x224, 3600 frames, 60 fps); `idle_contact.png`
697,998 B; `idle_contact.txt` 482 B; `idle_side_by_side.mp4` 9,812,550 B (644x224, 3000
frames, 60 fps).  The diff PNGs are 640x1372 and 8-55 kB each; the whole `build/pictures`
tree is 394 MB, 364 MB of it the per-frame PPMs.

Regenerate everything for one movie (the runs are reused when they already exist; delete
`build/pictures/before-1477ea6/runs/<movie>` to redo them, delete `build/pictures/before-1477ea6/bin` to take a new
binary snapshot):

```
./dev pictures MOVIE=level1
./dev pictures MOVIE=idle
```

The target is `mk/pictures.mk`; the `Makefile` already includes `mk/*.mk`, so no include
line was added.  It runs the frozen binaries, `tools/compare_runs.py` (game vs reference
and game vs rig, logs in `build/pictures/before-1477ea6/<movie>/`) and
`python3 tools/frame_pictures.py all`.  Individual steps:

```
build/pictures/before-1477ea6/bin/ristar-headless --rom rom/ristar.md --movie movies/level1.txt \
  --frames 3600 --frame-every 1 --out build/pictures/before-1477ea6/runs/level1/game
build/pictures/before-1477ea6/bin/refemu --rom rom/ristar.md --movie movies/level1.txt \
  --frames 3600 --frame-every 1 --out build/pictures/before-1477ea6/runs/level1/ref
build/pictures/before-1477ea6/bin/rig --cycles build/pictures/before-1477ea6/bin/musashi_cycles.bin --rom rom/ristar.md \
  --movie movies/level1.txt --frames 3600 --out build/pictures/before-1477ea6/runs/level1/rig
python3 tools/compare_runs.py build/pictures/before-1477ea6/runs/level1/game build/pictures/before-1477ea6/runs/level1/ref
python3 tools/frame_pictures.py offsets --ours ... --reference ... --out build/pictures/before-1477ea6/level1
python3 tools/frame_pictures.py stats   --ours ... --reference ... --out build/pictures/before-1477ea6/level1
python3 tools/frame_pictures.py matches --ours ... --reference ... --out build/pictures/before-1477ea6/level1
python3 tools/frame_pictures.py diff    --ours ... --reference ... --out build/pictures/before-1477ea6/level1
python3 tools/frame_pictures.py contact --ours ... --reference ... --out build/pictures --name level1
python3 tools/frame_pictures.py video   --ours ... --reference ... --out build/pictures --name level1
```

`tools/frame_pictures.py` uses only the Python standard library; `ffmpeg` (from the dev
shell) encodes the video.  The frame numbers in the contact sheets are drawn with a small
built-in 5x7 digit font; the caption file next to each sheet gives each row's frame and
the y offset of both panels.

What a person sees at the sampled `level1` frames: 300 - black star field with the moon at
the bottom left and a large "2" logo (boot sequence); 900 - the Ristar title screen with
GAME START / OPTION and the Ristar character; 1500 - the "ROUND 1 PLANET FLORA" card;
2400 - gameplay in Planet Flora with Ristar, the HUD timer and stars; 3300 - the same
level, further along, HUD timer lower.

### 7. Verdict

* Are the differing frames the same pictures arriving early or late?  **For `idle`'s
  cutscene, yes, and they arrive early**: frames 2576-2588 are pixel-identical to the
  reference 1-3 frames later, 88 frames (2831-2918) are pixel-identical to the reference 5
  frames later, and the palette fade is ahead by the same amount.  **For `level1` and the
  rest of `idle`, no**: 1514 of 1515 `level1` differing frames and 302 of 407 `idle`
  differing frames are identical to no reference picture anywhere in the movie, and the
  best pixel-wise match is the same frame.
* Are they wrong pictures?  **Not in the gross sense** (no missing sprites, no wrong
  palette, no wrong scroll, no garbage), but they do carry genuinely different pixels: a
  small flying creature drawn on one side and not the other, a few sprite-edge and HUD
  pixels, and the twinkle phase in `idle` 2941-2999.  Those are wrong pixels inside an
  otherwise correct picture, consistent with a slightly different object state (work RAM
  differs from frame 168) and with the sprite tile data (VRAM) differing on exactly those
  frames; CRAM and VSRAM are equal on them, so palette and scroll are ruled out.
* The one whole-screen palette difference (`idle` 2578-2620, one 3-bit step, 68k pixels on
  the worst frames) is the fade running 2-5 frames ahead, not a wrong palette.

### 8. Not determined

- Why our cutscene runs ahead by 1-5 frames: the object state already differs from frame
  168 through the known cycle/interrupt differences, but no trace was run to attribute each
  step of the lead.
- The exact object or VRAM write behind each differing `level1` pixel: that needs VDP state
  and object-table tracing at those frames, not done here.
- Whether the "flying creature" difference is one object present/absent or the same object
  at a different point of its path: the pixels differ (no local or temporal shift matches),
  but the object table was not read.
- `idle` 2589-2830: the lead grows from ~3 to 5 frames and no frame is pixel-identical to
  any reference frame, with 39-702 pixels left after the best shift; the cause of the
  residual (a fractional fade step, or the alternating-field phase) was not separated.
