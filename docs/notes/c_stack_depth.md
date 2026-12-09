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
uint32_t slot = c->a[7];          /* after the PC push, before the SR push */
...
while ((c->pc & 0xFFFFFFu) != (ret_pc & 0xFFFFFFu)) {
  if (m68k_slot_popped(c, slot)) return 1;
  if (!m68k_resume(c)) { ... m68k_trap(c, ret_pc, "interrupt handler returned to ... instead"); }
}
```

`m68k_resume` looks `c->pc` up in `m68k_functab` and calls that function; it
returns 0 when no function owns the address.

There is a rule that records the 68000 address of each waiting frame's return
slot and compares it with A7 after the callee returns (`m68k_slot_popped` in
`src/platform/m68k.h`): the slot is the value of A7 immediately after the
return address is pushed (immediately after the PC push and before the SR
push for an interrupt), and the slot is popped when
`(c->a[7] & 0xFFFFFF) > (slot & 0xFFFFFF)`. The three ways a waiting C frame
can stop waiting are:

1. `c->pc` reaches its `RET` (a normal return, including a callee that
   dispatched to another function which later `rts`ed back to `RET`);
2. the slot is popped (the 68000 abandoned this return address): the frame
   returns at once without touching any CPU field, the bus, `pending` or the
   trace, and the frame that owns `c->pc` (or `m68k_run`) continues;
3. `m68k_resume` returns 0 (`pc` is not a function entry). The generated
   function then returns to its C caller, whose resume loop retries the same
   `pc` and also gets 0, so the C chain unwinds frame by frame until
   `m68k_run` (unknown-target trap) ends the program.

A 68000 return address that is abandoned therefore no longer keeps its C frame
alive until the resumed code happens to reach its `RET`: the first frame that
regains control sees the popped slot and returns.

Two shapes abandon a return address in this game:

- dropping the slot: the callee adds 4 to A7 before `rts`, so the `rts` pops
  the caller's return slot;
- rewriting the exception frame: an interrupt handler stores a new PC in its
  own stacked frame (`move.l #$6C6C,(2,a7)` at 004302), so `rte` leaves the
  interrupted code and returns somewhere else.

The first shape usually does **not** leak: the `pea target / rts` dispatchers
(0557B2, 055828, the 0C8000 RAM trampolines) pop only the pushed word and
return to a continuation that eventually `rts`es to the waiting `RET`, so the
resume loop exits normally, and the slot test keeps the frame (A7 is back at
the slot). A dispatcher that *replaces* its own return slot in place and
`rts`es to a new address is classified `dead` at that frame (A7 is above the
slot), and the next waiting frame resumes the new address because its own slot
is still there; that is the "replaces its slot in place" row of review 0004
section 1 and needs no entry for the replaced slot's caller.

The second shape leaked before this rule: the interrupted job's `RET` is never
reached again, so the frame waiting for it stayed alive, and the resume of the
saved decoder PC ran *inside* the previous `m68k_interrupt` frame. The slot
test now returns the interrupt frame dead at the `rte`, and the frame waiting
for the main loop's continuation reschedules the saved PC in its own C
frame.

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
  resume loop, `if ((c->pc & 0xFFFFFFu) != RET) m68k_stack_abandon(c, return_slot);`
  under `#ifdef M68K_TRACE`. `m68k_interrupt` emits the same check after the
  handler returns when `pc != ret_pc`, passing the exception frame's slot.
  Each event is written as
  `abandon <index> <pc> -> <target> depth <bytes> dead|alive`; `<pc>` is the
  `rts`/`rte` that left the frame and the last field applies the slot test to
  the frame that logs the event. One abandonment is therefore normally logged
  twice: `dead` where the exception frame or replaced slot was detected, and
  `alive` at the waiting frame that then resumes the continuation.
- The log is enabled by the environment variable: `RISTAR_STACK_LOG=FILE`.
  With the variable unset the probe costs one call and one branch per
  instruction and writes nothing.
- The probe changes no CPU state, so the instruction trace and the frame
  columns are unchanged (`trace-compare` still passes).

## 3. Measurements (question b)

Command (the same for both movies; `--trace-hash` and `--out` are only needed
for the identity checks):

```
RISTAR_STACK_LOG=/tmp/stack-level1.log build/ristar-trace --trace-cycles \
  --rom rom/ristar.md --movie movies/level1.txt --frames 3600 \
  --out /tmp/run-level1 --trace-hash /tmp/trace-level1.txt
```

Depth is in bytes below the local in `main`.

Before review 0004 (commit b4943c7), the same two runs gave:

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

After the cooperative unwind (`m68k_slot_popped`, review 0004) the same
commands with `--trace-cycles` and `--out`:

| frame | idle depth | level1 depth |
|---|---|---|
| 0 | 200 | 200 |
| 600 | 392 | 392 |
| 1200 | 248 | 248 |
| 1800 | 248 | 248 |
| 2400 | 248 | 248 |
| 3000 | 248 | 248 |
| last logged (2998 / 3598) | 248 | 248 |

| movie | maximum depth | at instruction | frame ends logged |
|---|---|---|---|
| idle 3000 | 1112 | 16464844 | 2999 |
| level1 3600 | 1128 | 20597814 | 3599 |

`idle` is flat: after the first interrupt window the frame-end depth is 248
with +-16 noise for the rest of the run, and the maximum (1112) is a transient
handler call chain. Its 24,201 abandonment events (23,620 alive, 581 dead at
slot-replacing dispatchers) do not raise the frame-end depth.

`level1` is flat after frame 600: the 102 level-change deferrals now unwind
their C frames instead of nesting them. Depth at frame 1200 is 248, and it
stays at 248 through frame 3598.

The instruction trace and the frame columns are unchanged: `end 34126904
65732b594419312f` and `end 41484520 2246b6acd9acbd7c` are identical to the
baseline with time included, and `tools/compare_runs.py` reports all six
columns `equal=compared` against both the baseline and `build/rig`.

Abandonment counts per 68000 address for `level1` after the change (`dead`
means the slot was popped at that frame, `alive` means the frame resumes the
continuation):

| address | target | dead | alive | before |
|---|---|---|---|---|
| 0042E8 | 006C6C | 102 | 102 | `interrupt handler returned` case, +352 bytes each |
| 055B46 | 055828 | 0 | 2385 | no leak (dispatcher) |
| 0C8BAC | 0C8844 | 521 | 0 | no leak (drops its return: addq #4,a7; rts) |
| 0C8BB4 | 0C8856 | 447 | 0 | no leak (drops its return: addq #4,a7; rts) |
| 055B26 | 055828 | 0 | 421 | no leak (dispatcher) |
| 055BD0 | 055828 | 0 | 219 | no leak (dispatcher) |
| 055C04 | 055828 | 0 | 201 | no leak (dispatcher) |
| 0558E0 | 0557B2 | 0 | 36 | no leak (dispatcher) |
| 055B4E | 0557B2 | 0 | 18 | no leak (dispatcher) |
| 055BEE | 0557B2 | 0 | 14 | no leak (dispatcher) |
| 055B34 | 0557B2 | 0 | 13 | no leak (dispatcher) |
| 0CA0A8 | 0C8844/0C8856/0C886E/0C8880/0C86A6 | 32 | 0 | no leak (drops two: addq #8,a7; rts) |
| 015A4A | 01EC7C | 2 | 0 | no leak |

The 102 `0042E8` events are logged twice: `dead` at the exception frame inside
`m68k_interrupt` (depth 400), and `alive` at the main loop's `jsr $006490`
resume loop (depth 160), which is the frame that now resumes `$006C6C` and
reclaims the level. `idle` has the same dispatcher events (24,201, led by
055B46 -> 055828 with 19,170 alive) and none of 0042E8.

For the WebAssembly stack size: the measured worst case for these two movies
is now 1,128 bytes, a bounded transient call chain rather than a function of
the number of level loads. A 64 KiB `-sSTACK_SIZE` still leaves a wide margin.

## 4. The rule that bounds the growth (question c)

The implemented rule is a stack-pointer test at the points where a frame waits,
not a new interpreter. For each translated call the generated C keeps one
`uint32_t return_slot` local per function, assigned immediately **after** the
return address is pushed. `m68k_interrupt` takes the equivalent value
immediately **after** the PC push and before the SR push of its 6-byte
exception frame. `m68k_slot_popped(c, slot)` is
`(c->a[7] & 0xFFFFFF) > (slot & 0xFFFFFF)`:

```c
while ((c->pc & 0xFFFFFF) != RET) {
  if (m68k_slot_popped(c, return_slot) || !m68k_resume(c)) return;
}
```

On a normal `rts` the pc is `RET`, so the test is not consulted. On a normal
`rte` A7 returns to exactly the remembered value. The interrupt deferral pops
the exception frame and then the stub's `rts` pops the caller's word, so A7
ends above the slot.

Why this is enough for the shapes seen here:

- normal return: `pc == RET`, the test is not consulted;
- `pea X / rts` dispatch: A7 is back where it was after the push, so the frame
  stays and the resume loop keeps running until the continuation `rts`es to
  `RET`;
- dropped return (`addq #4,a7; rts`): A7 is 4 above the slot, so the frame
  returns immediately;
- the level-change `rte` (0042E8): the handler's exception frame is above the
  interrupted job's jsr slot, and the frame waiting for the main loop's
  continuation is the owner; it sees `pc == $000508` after the stub's `rts`
  and continues in its own C frame instead of nesting a new main loop;
- a callee that *replaces* its own return slot in place and `rts`es: the
  `rts` pops the replaced slot, so A7 ends 4 above it and the frame is dead;
  the caller's caller then resumes the new address because its own slot is
  still there. The earlier note called this a limitation: that was wrong.
  None of these shapes needs a shadow return-address stack.

The test alone is not enough: the abandoned 68000 code was run *nested* inside
the dead C frame, and when the handler's stub `rts`es the control is inside
`m68k_sync`/`INSN`, which must not continue executing the interrupted
instruction. The implemented unwind status is:

1. `m68k_sync`, `m68k_irq` and `m68k_irq_in_insn` return an `int`
   ("unwound", `warn_unused_result`); `m68k_sync` returns 1 immediately after
   `m68k_irq` reports it, without another loop iteration (its `pc` is stale).
2. `INSN` becomes `if (c->cycles >= c->cycle_end && m68k_sync(c, pc)) return;`
   (the sync runs before the instruction, so returning is safe and the
   instruction has not executed). `SYNC` in `src/platform/m68k_hand.h` does the
   same through `m68k_sync_point`.
3. `m68k_interrupt`, after the handler returns with `pc != ret_pc`, checks the
   A7 rule; if the slot was popped it sets `c->jump_from = c->insn_pc` and
   `c->jump_kind = 'u'` (so a later trap names the `rte`) and returns 1 instead
   of entering its resume loop or flushing `pending`.
4. Each generated resume loop checks `m68k_slot_popped` before `m68k_resume`;
   `m68k_run` still treats a remaining `c->pc` as an ordinary dispatch through
   the unchanged function table.
5. `m68k_call`/`m68k_call_indirect` return 0 for a dead frame and for an
   unknown continuation, 1 for a normal return. `SYNC` and the call helpers
   contain a `return`, so the replacement contract restricts them to the
   replacement's own `void` function body.

The tests added with the rule:

- `tests/translate/run_tests.py`: `replace_slot_unwinds`,
  `drop_return_to_entry`, `drop_return_jump_on`, the depth check in the
  existing `pea_rts`, `irq_handler_rewrites_pc`,
  `irq_in_sr_write_unwinds`, `recursion_same_ret`, `unwind_to_run_unknown`,
  `soak_replace_slot_100k` and `soak_irq_deferral_100k`, the soak cases at both
  `-O1` and `-O0`. Before the rule the two soaks grew to 6.4 MB / 8 MB of C
  stack (the first) and died with SIGSEGV (the second); after it the maximum
  depth equals the depth at the tenth event and stays under 4 KiB.
- `tests/platform/test_core.c`: `irq-return-reports-continue`,
  `irq-rewritten-pc-reports-unwound`, `irq-pea-rts-not-unwound`,
  `irq-in-insn-unwound`, `insn-returns-before-interrupted-insn`.
- `tests/hand`: `m68k_call` status for a dead frame, an unknown continuation
  and a normal return, and `SYNC` leaving a replacement before a marker write.

Known shape not fixed by this rule (review R5, phase 2 if ever needed): a
callee that drops its return address and jumps (`musttail`) into code that
never returns leaves the frames below alive forever; detection happens only
when a frame regains control. It does not occur measurably in `idle` or
`level1`: the frame-end depth is flat after frame 600 in both movies.

Observation (not changed in this task): with the new rule the
`db/entries.txt` line for `000508` is no longer needed for `level1`. The main
loop's frame waiting at the `jsr $006490` slot is alive, sees `pc == $000508`
after the stub's `rts`, and continues at the label; no `m68k_resume` lookup of
`000508` is required any more. The line stays for now; removing it is a
separate database change and it is still shared with other movies.
