# C stack depth of the translated game

Every 68000 call in the translated game is a C call. This note answers three
questions with measurements from `build/ristar-trace`: what happens to the C
stack when 68000 code abandons a return address, how deep the stack gets on
`idle` (3000 frames) and `level1` (3600 frames), and whether that depth grows
over time.

## 1. What a call looks like and what abandonment does (question a)

`tools/m68k/program.py` translates a static call (`ProgramFlow.call`) into:

```c
c->a[7] -= 4;
wr32(c->a[7], RET);
fn_TARGET(c);
while ((c->pc & 0xFFFFFFu) != RET) { if (!m68k_resume(c)) return; }
goto L_RET;                    /* or a guaranteed tail call when RET is foreign */
```

An indirect call and an interrupt use the same shape. `m68k_interrupt` in
`src/platform/m68k_rt.c` pushes the 6-byte exception frame, dispatches the
handler with `m68k_jump` (a guaranteed tail call) and then runs

```c
while ((c->pc & 0xFFFFFFu) != (ret_pc & 0xFFFFFFu)) {
  if (!m68k_resume(c)) { ... m68k_trap(c, ret_pc, "interrupt handler returned to ... instead"); }
}
```

`m68k_resume` looks `c->pc` up in `m68k_functab` and calls that function; it
returns 0 when no function owns the address.

There is **no rule that records the 68000 stack pointer at a call and compares
it later**, and no rule that compares the popped return address with the
return address the C frame is waiting for. The only ways a waiting C frame can
stop waiting are:

1. `c->pc` reaches its `RET` (a normal return, including a callee that
   dispatched to another function which later `rts`ed back to `RET`), or
2. `m68k_resume` returns 0 (`pc` is not a function entry). The generated
   function then returns to its C caller, whose resume loop retries the same
   `pc` and also gets 0, so the C chain unwinds frame by frame until
   `m68k_run` (unknown-target trap) or `m68k_interrupt` (the trap quoted above)
   ends the program.

A 68000 return address that is abandoned therefore keeps its C frame alive
until the resumed code happens to reach its `RET` or the program ends, and
the frames above it too. A C frame only dies when its own `RET` is reached;
there is no path that says "my caller's return slot is gone, so I can
return".

Two shapes abandon a return address in this game:

- dropping the slot: the callee adds 4 to A7 before `rts`, so the `rts` pops
  the caller's return slot;
- rewriting the exception frame: an interrupt handler stores a new PC in its
  own stacked frame (`move.l #$6C6C,(2,a7)` at 004302), so `rte` leaves the
  interrupted code and returns somewhere else.

The first shape usually does **not** leak: the `pea target / rts` dispatchers
(0557B2, 055828, the 0C8000 RAM trampolines) pop only the pushed word and
return to a continuation that eventually `rts`es to the waiting `RET`, so the
resume loop exits normally. The second shape leaks, because the interrupted
job's `RET` is never reached again.

## 2. Probe (trace build only)

The probe lives entirely behind `#ifdef M68K_TRACE`, so `build/ristar`,
`build/ristar-headless` and the platform test do not contain it.

- `main` takes the address of a local (`options`) and passes it to
  `m68k_stack_begin`; every measurement is `base - &local`.
- `m68k_trace` (called before every traced instruction) and `m68k_sync`
  (at a hardware sync) sample the depth. New maxima are written as
  `max <bytes> insn <index>`.
- At every frame end `m68k_sync` writes
  `frame <n> depth <bytes> max <bytes since last frame> events <n>`.
- `tools/m68k/program.py` emits, after each translated call and before its
  resume loop, `if ((c->pc & 0xFFFFFFu) != RET) m68k_stack_abandon(c);` under
  `#ifdef M68K_TRACE`. `m68k_interrupt` emits the same check after the handler
  returns when `pc != ret_pc`. Each event is written as
  `abandon <index> <pc> -> <target> depth <bytes>`; `<pc>` is the `rts`/`rte`
  that left the frame.
- The log is enabled by the environment variable: `RISTAR_STACK_LOG=FILE`.
  With the variable unset the probe costs one call and one branch per
  instruction and writes nothing.
- The probe changes no CPU state, so the instruction trace and the frame
  columns are unchanged (`trace-compare` still passes).

## 3. Measurements (question b)

Command (the same for both movies; no `--out` is needed):

```
RISTAR_STACK_LOG=/tmp/stack-level1.log build/ristar-trace \
  --rom rom/ristar.md --movie movies/level1.txt --frames 3600
```

Depth is in bytes below the local in `main`.

| frame | idle depth | level1 depth |
|---|---|---|
| 0 | 200 | 200 |
| 600 | 392 | 392 |
| 1200 | 248 | 29112 |
| 1800 | 248 | 36152 |
| 2400 | 248 | 36152 |
| 3000 | 248 | 36152 |
| last logged (2998 / 3598) | 248 | 36152 |

| movie | maximum depth | at instruction | frame ends logged |
|---|---|---|---|
| idle 3000 | 1096 | 16464844 | 2999 |
| level1 3600 | 37016 | 20370178 | 3599 |

`idle` is flat: after the first interrupt window the frame-end depth is 248
with +-16 noise for the rest of the run, and the maximum (1096) is a transient
handler call chain. Its 24,201 abandonment events are the `pea`/`rts`
dispatchers and do not raise the frame-end depth.

`level1` grows in one window only:

- depth at frame 798 is 232; the level-change deferral starts at frame 798 and
  ends at frame 1297;
- every deferral adds exactly **352 bytes**: 102 events at `0042E8 -> 006C6C`
  (an `rte`), first at instruction 9,604,701 with depth 464, last at
  instruction 15,380,843 with depth 36,016, and all 101 consecutive depth
  deltas between those events are +352;
- the frame-end depth therefore climbs +368 every 5 frames during that window
  (the 16-byte difference is frame-end sampling noise), 35,904 bytes in total;
- from frame ~1300 to the end of the run the depth is constant at 36,152
  (+-64 depending on where in the current call chain the frame ends).

Growth rate: 352 bytes per deferral event, 0 bytes per frame outside the
transition window, about 10 bytes per frame when averaged over the whole
3600-frame run (35,904 / 3600). It is a bounded step per event, not a
per-frame leak: there are no deferrals after frame 1297, so the depth stops
growing.

Abandonment counts per 68000 address for `level1` (the `rts`/`rte` that left
the frame, and where it went):

| address | target | count | leaks? |
|---|---|---|---|
| 0042E8 | 006C6C | 102 | yes, +352 bytes each |
| 055B46 | 055828 | 2385 | no (dispatcher, returns to RET) |
| 0C8BAC | 0C8844 | 521 | no |
| 0C8BB4 | 0C8856 | 447 | no |
| 055B26 | 055828 | 421 | no |
| 055BD0 | 055828 | 219 | no |
| 055C04 | 055828 | 201 | no |
| 0558E0 | 0557B2 | 36 | no |
| 055B4E | 0557B2 | 18 | no |
| 055BEE | 0557B2 | 14 | no |
| 055B34 | 0557B2 | 13 | no |
| 0CA0A8 | 0C8844/0C8856/0C886E/0C8880/0C86A6 | 32 | no |
| 015A4A | 01EC7C | 2 | no |

`idle` has the same dispatcher events (24,201, led by 055B46 -> 055828 with
19,170) and none of 0042E8.

The 352 bytes one deferral costs are the C frames that stay alive:
the decoder chunk's call chain that was interrupted (the translated
functions plus the `m68k_sync`/`m68k_jump` frames), the `m68k_interrupt`
frame, and the handler's call chain. The next deferral nests another copy of them, because the resume of the
saved decoder PC runs *inside* the previous `m68k_interrupt` frame.

For the WebAssembly stack size: the measured worst case for these two movies
is 37,016 bytes. A safe build budget for the same code should be at least
64 KiB, and a level with several transitions would need 352 bytes for each
deferral that is left unreclaimed, so the number should be re-measured if the
call rule is not changed.

## 4. Smallest rule that would bound the growth (question c)

Do not implement this here; it is a decision for a later task.

The smallest rule is a stack-pointer test at the points where a frame waits,
not a new interpreter. For each translated call remember the 68000 A7
immediately **after** the return address is pushed (so the remembered value is
the address of the frame's return slot). For an interrupt remember A7
immediately **before** the 6-byte exception frame is pushed:

```c
uint32_t sp = c->a[7];          /* call: after the push; interrupt: before it */
...
if ((c->pc & 0xFFFFFFu) != RET && c->a[7] > sp) return;   /* slot popped: dead */
```

On a normal `rts` the pc is `RET`, so the test is not consulted. On a normal
`rte` A7 returns to exactly the remembered value. The interrupt deferral pops
the exception frame and then the stub's `rts` pops one more word, so A7 ends
4 bytes above it.

Why this is enough for the shapes seen here:

- normal return: `pc == RET`, the test is not consulted;
- `pea X / rts` dispatch: A7 is back where it was after the push, so the frame
  stays and the resume loop keeps running until the continuation `rts`es to
  `RET`;
- dropped return (`addq #4,a7; rts`): A7 is 4 above the slot, so the frame
  returns immediately;
- the level-change `rte` (0042E8): the handler pops the 6-byte exception frame
  and then the stub `rts` pops the caller's word, so A7 ends 4 above the value
  remembered before the exception frame was pushed; `m68k_interrupt` returns
  instead of resuming.

Limitation: a callee that *replaces* its own return slot in place and `rts`es
to an address that never returns to `RET` leaves A7 at the slot address, so
this test does not catch that shape. None is observed in the two movies. A
stricter variant would keep the waiting return address in the C frame and
compare the popped value with it (a small return-address stack in `struct
cpu`), at the cost of one word per live frame.

The test alone is not enough: the abandoned 68000 code is currently run
*nested* inside the dead C frame, and when the handler's stub `rts`es the
control is inside `m68k_sync`/`INSN`, which must not continue executing the
interrupted instruction. The rule therefore needs an unwind status:

1. `m68k_sync` returns an `int` ("unwound"); `INSN` becomes
   `if (m68k_sync(c, pc)) return;` (the sync runs before the instruction, so
   returning is safe and the instruction has not executed).
2. `m68k_interrupt`, after the handler returns with `pc != ret_pc`, checks the
   A7 rule; if the slot was popped it returns the unwound status instead of
   entering its resume loop.
3. Each generated resume loop, before resuming, checks its own state: if
   `pc == RET` clear the status and continue at `RET` (this frame is the owner
   of the continuation); otherwise, if the A7 rule says this frame's slot is
   popped, return and keep unwinding; otherwise resume as today.
4. `m68k_run` treats a remaining status as an ordinary dispatch.

Tests this rule needs:

- `tests/translate/run_tests.py`: a callee that drops its return address and
  `rts`es to the caller's caller must make the caller's C frame return (depth
  back to the baseline), not stay in the resume loop; the existing
  `drop_return` case covers the result values, a new case must cover the
  depth.
- `tests/translate/run_tests.py`: the existing `pea_rts` dispatcher case must
  still resume nested and reach `RET` (the A7 test must not unwind it).
- `tests/platform/test_core.c`: an interrupt handler that stores a new PC in
  its own frame and `rte`s (or `rts`es past the frame) must report "unwound"
  and must not let the interrupted instruction run; a handler that returns to
  `ret_pc` must not report anything.
- `level1` 3600 and `idle` 3000 with `RISTAR_STACK_LOG`: the frame-end depth
  after the transition window must return to the pre-transition baseline
  (+-64), the maximum must stay in the low kilobytes, and trace-compare and
  the six frame columns must stay identical.
- normal call/return, tail calls, indirect calls and the `unknown target`
  traps must be unchanged.
