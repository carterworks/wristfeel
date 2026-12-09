# Frame differences against the reference recording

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

## 1. State of the binaries

`build/ristar-headless`, `build/oracle/rig` and `build/oracle/refemu` were copied to
`build/pictures/bin/` at the start of this work (other workers were editing `src/platform`
and rebuilding `build/`).  All runs below used only those copies.  SHA-256:

```
fb33463e4c57bdf6f822768d5f79f49bacabe18c017dda82d98fc44e237b8eec  musashi_cycles.bin
f328539ff944d187bdafa33ba86c8bd74c22732bcac1a915d5dad509a715cadd  refemu
c85139af44bec2ff7e8e11a5349834bb2fc0dd90af6a3ae89a6b19946fa894c1  rig
d675ef83bb4f2a7470e76f43b10935e8beb8aa6a3264649e3fc975fdaea59c8f  ristar-headless
```

`build/pictures/bin/SHA256SUMS` holds the same list.  `git log` head was `1477ea6 Log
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
game vs build/ref/idle     (build/pictures/idle/compare_game_ref.txt)
fb: compared=3000 equal=2593 first_diff=413
ram: compared=3000 equal=488 first_diff=168
vram: compared=3000 equal=2496 first_diff=181
cram: compared=3000 equal=2958 first_diff=2578
vsram: compared=3000 equal=2585 first_diff=2577
regs: compared=3000 equal=2999 first_diff=168

game vs build/ref/level1   (build/pictures/level1/compare_game_ref.txt)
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

Runs: `build/pictures/runs/<movie>/{game,ref,rig}/hashes.txt` and, for `game` and `ref`,
`frames/NNNNNN.ppm` for every frame (320x224).  The framebuffer hash covers the 320x240
framebuffer buffer; the PPM covers the 320x224 visible area.  Every hash-differing frame of
both movies also differs inside the visible area (checked over all 1922 differing frames),
so no difference is hiding in the 16 bottom rows.

## 2. Hash offsets, +-3 (part 1)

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

## 3. Pictures (part 2)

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

## 4. Are the differing pictures reference pictures from another time?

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

## 5. Why `level1` frames differ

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

## 6. Files (part 3) and how to regenerate

```
build/pictures/bin/                                  the four frozen binaries + SHA256SUMS
build/pictures/runs/<movie>/{game,ref,rig}/          hashes.txt, frames/*.ppm
build/pictures/<movie>/offsets.txt                   part-1 tables (per column, plus runs)
build/pictures/<movie>/pixel_stats.txt               pixel counts for every differing frame
build/pictures/<movie>/picture_matches.txt           identical reference frames anywhere
build/pictures/<movie>/diff_frames.txt               the chosen frames and their statistics
build/pictures/<movie>/diff_NNNNNN.png               three-panel pictures (640x1372)
build/pictures/<movie>/compare_game_ref.txt          game vs reference (six lines)
build/pictures/<movie>/compare_game_rig.txt          game vs rig (six lines)
build/pictures/level1_contact.png                    30 pairs, frame 0,120,...,3480 (640x27832)
build/pictures/level1_contact.txt                    row, frame, y of ours, y of reference
build/pictures/level1_side_by_side.mp4               all 3600 frames, ours left, ref right, 60 fps
build/pictures/idle_contact.png                      25 pairs, frame 0,120,...,2880 (640x23192)
build/pictures/idle_contact.txt
build/pictures/idle_side_by_side.mp4                 all 3000 frames, 60 fps
```

Sizes: `level1_contact.png` 1,017,200 B; `level1_contact.txt` 582 B;
`level1_side_by_side.mp4` 7,143,183 B (644x224, 3600 frames, 60 fps); `idle_contact.png`
697,998 B; `idle_contact.txt` 482 B; `idle_side_by_side.mp4` 9,812,550 B (644x224, 3000
frames, 60 fps).  The diff PNGs are 640x1372 and 8-55 kB each; the whole `build/pictures`
tree is 394 MB, 364 MB of it the per-frame PPMs.

Regenerate everything for one movie (the runs are reused when they already exist; delete
`build/pictures/runs/<movie>` to redo them, delete `build/pictures/bin` to take a new
binary snapshot):

```
./dev pictures MOVIE=level1
./dev pictures MOVIE=idle
```

The target is `mk/pictures.mk`; the `Makefile` already includes `mk/*.mk`, so no include
line was added.  It runs the frozen binaries, `tools/compare_runs.py` (game vs reference
and game vs rig, logs in `build/pictures/<movie>/`) and
`python3 tools/frame_pictures.py all`.  Individual steps:

```
build/pictures/bin/ristar-headless --rom rom/ristar.md --movie movies/level1.txt \
  --frames 3600 --frame-every 1 --out build/pictures/runs/level1/game
build/pictures/bin/refemu --rom rom/ristar.md --movie movies/level1.txt \
  --frames 3600 --frame-every 1 --out build/pictures/runs/level1/ref
build/pictures/bin/rig --cycles build/pictures/bin/musashi_cycles.bin --rom rom/ristar.md \
  --movie movies/level1.txt --frames 3600 --out build/pictures/runs/level1/rig
python3 tools/compare_runs.py build/pictures/runs/level1/game build/pictures/runs/level1/ref
python3 tools/frame_pictures.py offsets --ours ... --reference ... --out build/pictures/level1
python3 tools/frame_pictures.py stats   --ours ... --reference ... --out build/pictures/level1
python3 tools/frame_pictures.py matches --ours ... --reference ... --out build/pictures/level1
python3 tools/frame_pictures.py diff    --ours ... --reference ... --out build/pictures/level1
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

## 7. Verdict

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

## 8. Not determined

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
